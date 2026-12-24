/** What `track` shows now, as a track of its own. Sent again every second, for whoever joins later. */
export async function still(track: MediaStreamTrack) {
	const video = document.createElement('video');
	video.muted = true;
	video.srcObject = new MediaStream([track]);
	await video.play();
	const canvas = Object.assign(document.createElement('canvas'), { width: video.videoWidth, height: video.videoHeight });
	const paint = canvas.getContext('2d')!;
	paint.drawImage(video, 0, 0);
	video.srcObject = null;
	const [picture] = canvas.captureStream().getVideoTracks();
	const again = setInterval(() => {
		if (picture.readyState === 'ended') return clearInterval(again);
		paint.drawImage(canvas, 0, 0);
	}, 1000);
	return picture;
}
