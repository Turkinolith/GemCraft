# Phone or tablet at the faceting machine

The bench companion shows the Cutting Assistant on a phone or tablet beside your faceting machine, over your home Wi-Fi. Any phone or tablet browser works, and there is nothing to install.

## Start

1. Open a design and choose **Tools > Cutting Assistant…**.
2. Choose **Phone / tablet…**, then **Start sharing**.
3. Scan the QR code with the device's camera, or type the address shown into its browser. The device must be on the same Wi-Fi network as the PC.

The first time, Windows may ask whether GemCraft can use the network. Allow it on **private networks**. GemCraft remembers the pairing, so a paired device reconnects after GemCraft restarts.

## What the device shows

- The current callout, such as **Facet 18 (G2, index 87)** and **cut to meetpoint of 4 (P4, index 81) and 17**. Facet numbers follow the cutting order. A facet from another tier gets its tier and index the first time it is named.
- The **angle** and **index** in large type. Imported designs show an **azimuth** in degrees instead of an index.
- The stone at that step, with the active facet in amber and each visible facet numbered. **Follow** turns the stone to face the current facet. **Crown**, **Side** and **Pavilion** give fixed views. Drag to turn, pinch to zoom, double-tap to reset. **#** hides the numbers.
- **Prev. Facet / Next Facet**, **Prev. Tier / Next Tier** and **Begin / End**, with back on the left and forward on the right.
- The instruction order. Tap a tier to show it complete.

The device and the Cutting Assistant stay in step: a step on either shows on both, even while the Cutting Assistant window is closed.

## Limits

- The device can only step through playback. It cannot change the design, the instruction order or any setting. Reorder instructions on the PC.
- Depth is not shown, since it depends on the size of the stone. Cut to the meetpoints the callout names.
- The device keeps the whole plan. If the Wi-Fi drops it keeps stepping on its own, then sends its position to the PC when the connection returns.
- **Keep screen on** asks the browser to keep the display awake. On a plain home-network page some browsers ignore this; if the screen still sleeps, set a longer screen timeout on the device.

## Privacy and security

- Sharing is off until you start it, and stops when you choose **Stop sharing** or close GemCraft.
- Only devices that scanned the pairing code (or typed its address) can read the plan. **New pairing code** disconnects every paired device.
- The page is plain HTTP on your local network, like most home devices. Use it on a home or shop network you trust, not on public Wi-Fi.

## How meetpoints are found

A facet's meetpoints are the corners of the stone, just before that facet is cut, that lie on its cutting plane. The stone is cut in instruction order, so each callout names the facets that are already there when you reach it. A corner on the stone's axis is called **the center point**. When a facet reaches more than three meetpoints, the callout names three and counts the rest.
