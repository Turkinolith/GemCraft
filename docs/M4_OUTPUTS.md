# Images, animation and graphs

The render dock offers Save image, Animation and Record orbit. Outputs use the committed stone and a captured copy of its material, lighting and camera. Pending cuts are excluded even when the live render is displaying one; apply CUT/APPLY to export that shape. The output panel and button tooltips state this distinction. Creating an output never changes the design.

Save image creates a PNG with the production GPU optical renderer. Set width, height and antialiasing samples. A still can use up to 8 million pixels and 256 samples. These samples improve subpixel edges; they are not a physical-fidelity guarantee.

Animation creates a complete horizontal turntable. Record orbit arms the next drag inside the optical image: drag to start, release to finish, then choose a destination. Recorded camera positions are replayed and rendered again, rather than capturing desktop screenshots. At least two frames are required. Maximum 240 frames, 2048 pixels per dimension and 64 million total frame pixels. Reduce resolution or frames for long animations.

GIF uses a fixed 256-color RGB palette without artificial dithering. Color quantization is inherent in GIF; use PNG for full-color stills. Frame delays are rounded cumulatively to GIF centiseconds, preserving total duration (24 FPS alternates 40/50 ms). Animated outputs loop continuously. Limits: 128 MiB encoded GIF and 50 FPS.

Tilt Performance offers Save graph (PNG), Save data (CSV) and Save tilt GIF after a completed sweep. Graph/data retain full and optional table statistics. A tilt GIF re-renders the diagnostic classification at the chosen output resolution; it is separate from polished-light rendering. X-axis frames precede Y-axis frames.

All outputs show an explicit destination and progress. Relative filenames resolve beside the executable. Existing files require a replacement checkbox and retain one .bak. Cancel discards unfinished bytes; no final file is written. GPU cancellation is checked between sample batches/frames, so a running GPU batch can finish first. An unwritable destination reports an error and never redirects to a profile folder. Output rendering is currently serialized with the preview on the same GPU and can temporarily slow interaction.
