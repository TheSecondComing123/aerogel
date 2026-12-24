//! Standalone main-thread physical test harness. Never called from GPUI.
//! Input is explicit commands; no default room, picker selection or capture.
use super::*;
use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
use objc2_screen_capture_kit::{
    SCContentSharingPicker, SCContentSharingPickerConfiguration, SCContentSharingPickerMode,
    SCContentSharingPickerObserver,
};

use livekit_host::{HarnessWorker, Notice, WorkerCommand, WorkerNotice};

enum PickResult {
    Selected(u64, Retained<SCContentFilter>),
    Cancelled(u64),
}

thread_local! {
    // Only actual main-thread observer callbacks may place a filter here.
    static PICK_RESULT: RefCell<Option<PickResult>> = const { RefCell::new(None) };
}

struct PickerIvars {
    pending: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    capture_gate: Arc<Mutex<Option<Arc<Latest<Captured>>>>>,
}

impl PickerIvars {
    fn signal_terminal(&self, flag: &AtomicBool) {
        flag.store(true, Ordering::Release);
        if let Some(gate) = self.capture_gate.lock().unwrap().as_ref() {
            gate.request_stop();
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = PickerIvars]
    struct PickerObserver;
    unsafe impl NSObjectProtocol for PickerObserver {}
    unsafe impl SCContentSharingPickerObserver for PickerObserver {
        #[unsafe(method(contentSharingPicker:didUpdateWithFilter:forStream:))]
        fn chosen(&self, _: &SCContentSharingPicker, filter: &SCContentFilter, stream: Option<&SCStream>) {
            let state = self.ivars();
            // Do not accept system-side replacement/update. The explicit harness only
            // authorizes a fresh nil-stream choice once; a changed scope is terminal.
            if stream.is_some() { state.signal_terminal(&state.stop); return; }
            let id = state.pending.swap(0, Ordering::AcqRel);
            if id == 0 { state.signal_terminal(&state.stop); return; }
            if MainThreadMarker::new().is_none() {
                // No unchecked Send of SCContentFilter. Fail closed if OS delivers
                // picker callbacks off-main. Real-device verification must check this.
                state.signal_terminal(&state.failed);
                return;
            }
            let Some(filter) = (unsafe { Retained::retain((filter as *const SCContentFilter).cast_mut()) }) else {
                state.signal_terminal(&state.failed);
                return;
            };
            PICK_RESULT.with(|slot| *slot.borrow_mut() = Some(PickResult::Selected(id,filter)));
        }

        #[unsafe(method(contentSharingPicker:didCancelForStream:))]
        fn cancelled(&self, _: &SCContentSharingPicker, stream: Option<&SCStream>) {
            let state = self.ivars();
            if stream.is_some() { return; }
            let id = state.pending.swap(0,Ordering::AcqRel);
            if id == 0 { return; }
            if MainThreadMarker::new().is_none() {
                state.signal_terminal(&state.failed);
                return;
            }
            PICK_RESULT.with(|slot| *slot.borrow_mut() = Some(PickResult::Cancelled(id)));
        }

        #[unsafe(method(contentSharingPickerStartDidFailWithError:))]
        fn failed(&self, _: &NSError) {
            self.ivars().pending.store(0,Ordering::Release);
            self.ivars().signal_terminal(&self.ivars().failed);
        }
    }
);

/// One fresh selection per process. This avoids shared-picker nil-stream
/// callbacks ambiguously targeting a second request. Never coexists with
/// WebRTC's chooser or annotation watcher in this standalone process.
struct ScopedPicker {
    picker: Retained<SCContentSharingPicker>,
    observer: Retained<PickerObserver>,
    previous: Retained<SCContentSharingPickerConfiguration>,
    previous_max: Option<Retained<NSNumber>>,
    pending: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    capture_gate: Arc<Mutex<Option<Arc<Latest<Captured>>>>>,
}

impl ScopedPicker {
    fn present(id: u64) -> Result<Self,String> {
        let pending = Arc::new(AtomicU64::new(id));
        let stop = Arc::new(AtomicBool::new(false));
        let failed = Arc::new(AtomicBool::new(false));
        let capture_gate = Arc::new(Mutex::new(None));
        unsafe {
            let picker = SCContentSharingPicker::sharedPicker();
            if picker.isActive() { return Err("Another picker is already active; refusing to alter it.".into()); }
            let previous = picker.defaultConfiguration();
            let previous_max = picker.maximumStreamCount();
            let config = SCContentSharingPickerConfiguration::new();
            config.setAllowedPickerModes(SCContentSharingPickerMode::SingleWindow | SCContentSharingPickerMode::SingleDisplay);
            config.setAllowsChangingSelectedContent(false);
            let observer: Retained<PickerObserver> = msg_send![super(PickerObserver::alloc().set_ivars(PickerIvars {
                pending: pending.clone(), stop: stop.clone(), failed: failed.clone(), capture_gate: capture_gate.clone(),
            })), init];
            picker.setDefaultConfiguration(&config);
            picker.setMaximumStreamCount(Some(&NSNumber::new_u32(1)));
            picker.addObserver(ProtocolObject::from_ref(&*observer));
            picker.setActive(true);
            picker.present();
            Ok(Self { picker, observer, previous, previous_max, pending, stop, failed, capture_gate })
        }
    }
}

impl Drop for ScopedPicker {
    fn drop(&mut self) {
        self.pending.store(0,Ordering::Release);
        unsafe {
            self.picker.removeObserver(ProtocolObject::from_ref(&*self.observer));
            self.picker.setActive(false);
            self.picker.setDefaultConfiguration(&self.previous);
            self.picker.setMaximumStreamCount(self.previous_max.as_deref());
        }
        PICK_RESULT.with(|slot| { slot.borrow_mut().take(); });
    }
}

// Keep only the counters, never a source or pixel, after a session retires.
struct LastMetrics {
    id: u64,
    width: u32,
    height: u32,
    stats: Arc<Stats>,
}

fn status(owner: &Prototype, last: Option<&LastMetrics>) {
    if let Some(s) = last {
        let counters = &s.stats;
        let active = owner.session.as_ref().is_some_and(|session| session.id == s.id);
        println!("status generation={} session_exists={} dims={}x{} complete={} idle={} native={} adapter_forwarded={} busy={} replaced={} invalid={} rejected={} terminal={} uncertainty_drop={} cached_copies={} copy_failed={} replay_attempt={} replay_forwarded={}",
            s.id, active, s.width, s.height, counters.complete.load(Relaxed),
            counters.idle.load(Relaxed), counters.native.load(Relaxed), counters.forwarded.load(Relaxed),
            counters.busy.load(Relaxed), counters.replaced.load(Relaxed), counters.invalid.load(Relaxed),
            counters.rejected.load(Relaxed), counters.terminal.load(Relaxed), counters.uncertainty_drop.load(Relaxed), counters.copied.load(Relaxed),
            counters.copy_failed.load(Relaxed), counters.replay_attempt.load(Relaxed), counters.replay_forwarded.load(Relaxed));
        println!("disposition generation={} screen_callbacks={} invalid_sample={} started={} complete_unready={} missing_image={} other_status={} handoff_accepted={} worker_taken={}",
            s.id, counters.screen_callbacks.load(Relaxed), counters.invalid_sample.load(Relaxed), counters.started.load(Relaxed),
            counters.complete_unready.load(Relaxed), counters.missing_image.load(Relaxed),
            counters.other_status.load(Relaxed), counters.accepted.load(Relaxed), counters.worker_taken.load(Relaxed));
        println!("timings generation={} {}", s.id, counters.timings.summary(Instant::now()));
    } else { println!("status no capture session"); }
}

/// Build/run this example only on a person-controlled Mac, only when they
/// explicitly choose --dev-sck. It joins no room until typed "join", and
/// opens picker only after typed "pick"; capture only after typed "start".
pub fn run_developer_harness() -> Result<(),String> {
    let settings = dev_options::parse_args(std::env::args_os().skip(1))?;
    let main = MainThreadMarker::new().ok_or("developer harness requires the Mac main thread")?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e|e.to_string())?;
    let (worker, mut notices) = HarnessWorker::spawn(runtime.handle(), settings);
    let (mut owner, mut events) = Prototype::new(main,runtime.handle().clone(),Mode::Motion);
    let app = NSApplication::sharedApplication(main);
    if !app.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
        return Err("Could not activate standalone AppKit harness; did not open picker.".into());
    }
    app.finishLaunching();

    let (cmd, commands) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if cmd.send(line).is_err() { return; }
        }
        let _ = cmd.send("quit".into());
    });

    println!("AEROGEL SCK DEV: Motion (aspect-fit 1080p60), encrypted loopback room only.");
    println!("Encoder preference: {}, sender FEC: {} (requests, not verified until measured).", settings.encoder.label(), settings.fec.label());
    println!("No capture or connection yet. Commands: join, pick, start, status, stop, quit.");
    println!("Provide AEROGEL_URL, AEROGEL_TOKEN, AEROGEL_KEY for explicit local Join. No keys are printed.");
    println!("Pick/start at most once per run. Stop and restart explicitly for another selection.");
    std::io::stdout().flush().ok();
    let mut picker: Option<ScopedPicker> = None;
    let mut id: Option<u64> = None;
    let mut source_rx: Option<mpsc::UnboundedReceiver<NativeVideoSource>> = None;
    let mut source: Option<NativeVideoSource> = None;
    let mut joining = false;
    let mut joined = false;
    let mut started = false;
    let mut stopped = false;
    let mut quitting: Option<Instant> = None;
    let mut closed = None;
    let mut begin_sent = false;
    let mut last_metrics = None;

    loop {
        autoreleasepool(|_| {
            let deadline = NSDate::dateWithTimeIntervalSinceNow(0.025);
            if let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&deadline),unsafe { NSDefaultRunLoopMode },true) {
                app.sendEvent(&event);
            }
            app.updateWindows();
        });
        let result = PICK_RESULT.with(|slot| slot.borrow_mut().take());
        if let Some(result) = result {
            match result {
                PickResult::Selected(generation,filter) if !stopped && quitting.is_none() => {
                    match owner.selected(generation,&filter) {
                        Ok(rx) => {
                            source_rx=Some(rx);
                            if let (Some(picker), Some(session)) = (&picker, &owner.session) {
                                let gate=session.ingress.frames.clone();
                                let mut slot=picker.capture_gate.lock().unwrap();
                                *slot=Some(gate.clone());
                                if picker.stop.load(Ordering::Acquire) || picker.failed.load(Ordering::Acquire) {
                                    gate.request_stop();
                                }
                            }
                            let session = owner.session.as_ref().unwrap();
                            last_metrics = Some(LastMetrics {
                                id: session.id, width: session.ingress.width,
                                height: session.ingress.height, stats: session.ingress.stats.clone(),
                            });
                            println!("Selected and prepared. No capture yet; type start or stop.");
                        }
                        Err(e) => { eprintln!("selection rejected: {e}"); stopped=true; }
                    }
                }
                PickResult::Selected(generation,_) => { let _ = owner.control.selected(generation); }
                PickResult::Cancelled(generation) => { owner.cancel(generation); stopped=true; println!("Picker cancelled. No capture."); }
            }
        }
        if picker.as_ref().is_some_and(|p| p.failed.swap(false,Ordering::AcqRel) || p.stop.swap(false,Ordering::AcqRel)) {
            if let Some(generation)=id {
                owner.stop(generation);
                if !started { owner.cancel(generation); }
                worker.send(WorkerCommand::Revoke(generation));
            }
            stopped=true;
            println!("Picker failure, changed scope, or off-main callback; stopped (no fallback).");
        }
        while let Ok(event)=events.try_recv() {
            let terminal = matches!(&event, NativeEvent::Ended(_) | NativeEvent::Started(_,false));
            let unpublish = owner.on_native_event(event);
            if terminal || unpublish {
                if let Some(generation)=id { worker.send(WorkerCommand::Revoke(generation)); }
            }
            if terminal { stopped=true; println!("Native stream ended or failed; revoking. No restart."); }
        }
        if let Some(rx)=source_rx.as_mut() {
            if let Ok(frame_source)=rx.try_recv() { source=Some(frame_source); }
        }
        if !begin_sent && !stopped && quitting.is_none() && joined && source.is_some() {
            if let Some(generation)=id.filter(|g|owner.source_ready(*g)) {
                let gate=owner.session.as_ref().unwrap().ingress.frames.clone();
                let sent=worker.send(WorkerCommand::Begin {
                    generation, source:source.take().unwrap(), mode:Mode::Motion, gate,
                });
                begin_sent=true;
                if !sent { owner.published(generation,false); stopped=true; }
            }
        }
        while let Ok(notice)=notices.try_recv() {
            match notice {
                WorkerNotice::Joined => { joined=true; joining=false; println!("Joined encrypted loopback call. Type pick."); }
                WorkerNotice::JoinFailed => { joining=false; println!("Join failed. No capture."); }
                WorkerNotice::Begin { generation,id:None } => { owner.published(generation,false); stopped=true; }
                WorkerNotice::Begin { .. } => {}
                WorkerNotice::Transport(Notice::PublicationFinished { generation,success,.. }) => {
                    if owner.published(generation,success) { worker.send(WorkerCommand::Revoke(generation)); }
                    if !success { stopped=true; }
                }
                WorkerNotice::Transport(Notice::Ready { generation,id:track }) => {
                    if !stopped && quitting.is_none() && owner.control.live(generation)
                        && owner.session.as_ref().is_some_and(|s|s.id==generation && s.ingress.frames.active()) {
                        worker.send(WorkerCommand::Grant { generation,id:track });
                    } else { worker.send(WorkerCommand::Revoke(generation)); }
                }
                WorkerNotice::Transport(Notice::Settled { generation,.. }) => { owner.unpublished(generation,true); println!("Publication removed."); }
                WorkerNotice::Granted { generation,id:Some(track) } => {
                    if !stopped && quitting.is_none() && owner.control.live(generation) {
                        if let Some(s) = owner.session.as_ref().filter(|s|s.id==generation) {
                            s.ingress.publication_granted(generation,&track);
                        }
                        println!("Live generation={generation}. Verify motion and static replay at viewer.");
                    }
                },
                WorkerNotice::Granted { generation,id:None } => { owner.stop(generation); worker.send(WorkerCommand::Revoke(generation)); stopped=true; }
                WorkerNotice::Subscribed { generation,id:track } => {
                    if !stopped && quitting.is_none() && owner.control.live(generation) {
                        if let Some(s) = owner.session.as_ref().filter(|s|s.id==generation) {
                            s.ingress.subscriber(generation,&track);
                        }
                    }
                    println!("Viewer subscribed to generation={generation}; verify actual decoded pictures.");
                },
                WorkerNotice::Transport(Notice::Closing) | WorkerNotice::Disconnected => {
                    if let Some(g)=id { owner.stop(g); worker.send(WorkerCommand::Revoke(g)); }
                    stopped=true;
                    quitting.get_or_insert(Instant::now());
                    worker.send(WorkerCommand::Leave);
                }
                WorkerNotice::Transport(Notice::Closed(ok)) => println!("Transport room-close completed={ok}; waiting for worker."),
                WorkerNotice::Closed(ok) => {
                    closed=Some(ok); joined=false;
                    if let Some(g)=id {
                        owner.stop(g);
                        // Successful room close is terminal publication cleanup;
                        // native start/stop still has its own completion barrier.
                        if !started { owner.cancel(g); }
                        if ok { owner.unpublished(g,true); }
                    }
                    stopped=true; quitting.get_or_insert(Instant::now());
                    println!("Room closed={ok}.");
                }
            }
        }
        for command in commands.try_iter() {
            match command.trim() {
                "join" if !joining && !joined && quitting.is_none() && id.is_none() => {
                    match (std::env::var("AEROGEL_URL"),std::env::var("AEROGEL_TOKEN"),std::env::var("AEROGEL_KEY")) {
                        (Ok(url),Ok(token),Ok(key)) => { joining=worker.send(WorkerCommand::Join { url,token,key }); }
                        _ => println!("Missing local room credentials; did not join."),
                    }
                }
                "pick" if joined && !stopped && id.is_none() && quitting.is_none() => {
                    if let Some(g)=owner.request() {
                        id=Some(g);
                        match ScopedPicker::present(g) {
                            Ok(p) => { picker=Some(p); println!("Select explicitly in the Apple picker."); }
                            Err(e) => { owner.cancel(g); stopped=true; eprintln!("{e}"); }
                        }
                    }
                }
                "start" if joined && !started && !stopped && quitting.is_none()
                    && picker.as_ref().is_some_and(|p| !p.stop.load(Ordering::Acquire) && !p.failed.load(Ordering::Acquire)) => {
                    if let Some(g)=id.filter(|g|owner.start(*g)) {
                        started=true; println!("Starting explicitly authorized generation={g}.");
                    } else { println!("No prepared authorized selection; did not start."); }
                }
                "status" => status(&owner,last_metrics.as_ref()),
                "stop" | "quit" => {
                    if let Some(g)=id {
                        owner.stop(g);
                        if !started { owner.cancel(g); }
                        worker.send(WorkerCommand::Revoke(g));
                    }
                    if !started { drop(picker.take()); }
                    source_rx.take();
                    source.take(); stopped=true;
                    println!("Capture revoked; wait for native stop/removal acknowledgements.");
                    if command.trim()=="quit" {
                        quitting.get_or_insert(Instant::now());
                        worker.send(WorkerCommand::Leave);
                    }
                }
                _ => println!("Command not available in current state; no action."),
            }
        }
        // Keep observer and stream owner until native/room teardown completes.
        // Timeout while this loop is responsive means failure, not a hard kill.
        // Synchronous native handoff/worker join can block this thread. Process termination
        // releases the session, worker attempts fail-closed cleanup.
        if let Some(at)=quitting {
            if let Some(ok)=closed.filter(|_| owner.control.idle()) {
                drop(picker.take());
                status(&owner,last_metrics.as_ref());
                if ok { break; }
                return Err("room close failed; test failed (do not reuse process)".into());
            }
            if at.elapsed()>Duration::from_secs(15) {
                status(&owner,last_metrics.as_ref());
                return Err("teardown did not settle within 15s; test failed (do not reuse process)".into());
            }
        }
    }
    Ok(())
}
