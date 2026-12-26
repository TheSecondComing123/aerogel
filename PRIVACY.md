# What the server can see

Audio, video, shared screens, drawings, chat, file attachments, raised hands, reactions and what is said as text are encrypted between the people in a call. The key is in the part of the link after `#`, which browsers and the app never send.

| Who | Sees and hears the call | Knows anyway |
| --- | --- | --- |
| Anyone with the whole link | yes | everything |
| Anyone with the part before `#`, like a chat app making a preview | no | how many people are in the call, and whether it's locked. By joining, also who is in it, but then everyone sees them there |
| Whoever runs the server | no | who is in which call and when, names, addresses, who is talking, muted or sharing, and when someone writes, draws, offers or transfers a file, raises a hand, reacts, has a sentence written down or is asked about a recording, and while one is made, that it is. Also how often the app looks whether someone is at your link |
| Someone watching the network | no | that there is a call, and how big it is |

A few limits. A guest in a browser trusts the site to send an honest page, since that page holds the key; the app doesn't have that problem. And removing someone keeps them out while the call is locked, but doesn't change its key: once you unlock it, they can come back as someone new. Your own link stays the same from call to call, so anyone who ever had it can come by; get a new one if it got around. A link that lasts also lets whoever runs the server see which calls were in the same room.

And everyone in a call has the same key, so nothing sent with it proves who sent it. Whoever runs the server can't read or make up a message, but could send an old one again or say it came from someone else in the call.

Files offered in chat stay with the sender until requested by someone in the call. The offer (including the file name and size) and file bytes use the same encrypted data channel as chat. The relay can still see traffic sizes, timing and routing. This is group encryption, not private encryption to a selected recipient. Downloads are kept in memory until explicitly saved; files are not automatically opened, stored by Aerogel’s server, or included in recordings. Unsaved attachments expire when the call ends.
