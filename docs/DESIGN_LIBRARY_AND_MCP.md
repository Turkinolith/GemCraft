# Design Library and local MCP

## Open the offline library

In GemCraft, choose **Tools > Design Library…** and select the folder containing `catalog.json`. You can also name that folder `DesignLibrary` and place it next to `GemCraft.exe` for automatic discovery. GemCraft remembers the folder you choose in `portable-data/preferences.json` and opens it by default until you choose another one. Keep `catalog.json`, `designs`, and `source` together. The source collection is stored separately from the portable application ZIP.

### Preview designs

Switch **View** to **Gallery** to browse designs as thumbnails. Choose **Render** for a face-up image of each cut stone, or **Print-out** for the crown outline as it appears on the printed cutting sheet. Click a thumbnail to select it, or double-click to open the design.

The selected design shows a large face-up render next to the four print-out views (Crown, Side, Front, Pavilion) with their dimensions. With a compatible graphics processor, that render is path-traced with the stone's refractive index and dispersion. Gallery thumbnails use a faster approximation without dispersion.

These preview controls change only how designs look in the library, never the design files:

- **Stone colour** tints every render. It's on by default because most library designs are colourless; turn it off to show each design's own colour.
- **Stone type** previews every design as one material from the shared material list, using that stone's refractive index and dispersion. **Design's own** uses each design's saved material. A design opened from the library takes the chosen Stone type as its material, keeping its own colour; with **Design's own** it opens with its saved material. Choosing another material in the main Material list overrides it, and **Use design default (…)** at the top of that list restores the material saved in the file. Undo also reverts the Stone type in one step.
- **Lighting** uses an even overhead **Studio dome**, like a face-up gem photograph, or the **Main view** lighting so the selected stone looks as it does in the optical view.

**Shape** buttons filter by the outline seen face-up: Round, Oval, Cushion, Square, Rectangle, Octagon, Hexagon, Pentagon, Triangle, Pear, Navette, Heart, Shield and Other. Turn on several to see them together; **All** shows every shape. Each button shows how many designs match the other filters. Close variants share a button: Triangle includes trillions, Pear includes drops, Navette includes marquises, and Other includes unusual and unlabelled outlines.

Combine shapes with filters for design name, author last name, refractive index, length-to-width ratio, gear, and facet count. Hover over any filter for what it means. Numeric filters accept a number or a range such as `1.50-1.60`:

- **Refractive index** finds designs whose angles were worked out for that material, for example 1.54 for quartz or 1.76 for sapphire.
- **Length / width** is the face-up length divided by the width. 1 is as long as wide; 1.5 is half again as long.
- **Gear** is the index gear the design was written for; **Facets** is the total facet count.

**Clear filters** shows every design again. The list has a fixed, always-visible scroll bar. Turn on **Native designs only** to show records that can be opened. Select a result to open its native design or view a locally cached diagram or image. The source-page link is available when you're online.

The catalog distinguishes imports, reconstructions, files needing review, and missing sources. An imported entry passed native validation. Its note records whether its diagram has been compared. Keep the supplied design intact by saving edits as a new file.

Designs and references come from the [Gemology Project Faceting Designs index](https://www.gemologyproject.com/wiki/index.php?title=Faceting_Designs). Source pages and asset links are recorded in `inventory.json`, with cached files identified by their published checksums. Refer to the individual design page for attribution and usage terms.

## Start an independent MCP session

`GemCraftMcp.exe` runs offline over standard input and output. Point your MCP client at the executable and a folder for the agent's designs. Add `--library` to enable searches. Here is an example server entry for a client that accepts JSON configuration.

```json
{
  "mcpServers": {
    "gemcraft": {
      "command": "C:/Apps/GemCraft/GemCraftMcp.exe",
      "args": [
        "--workspace", "C:/GemCraft/AgentDesigns",
        "--library", "C:/GemCraft/DesignLibrary"
      ]
    }
  }
}
```

Create the workspace folder before starting the server. Each client process has its own document. The session supports opening catalog entries, starting a design, inspecting tiers, listing meetpoint targets, previewing and committing cuts, and undoing or redoing. Supply `--workspace` to open local design files and save new `.gemcraft` files. Saves require a new filename.

## Connect to an open desktop design

In GemCraft, choose **Tools > Local MCP connection…**, enable the connection, and choose **Copy connection code**. Start the MCP server with `--desktop` followed by the complete copied code. The code includes a key for a Windows named pipe restricted to the current Windows logon. Both modes can run in the same MCP server. Include `"target":"desktop"` for commands that should act on the open window. Update earlier configurations that used a session folder.

Run `design_inspect` first to get the current `desktop_revision`. Include it as `expected_desktop_revision` when committing, undoing, or redoing. Finish or clear an active edit or cut preview before an agent changes the desktop design. Changes are undoable in GemCraft. Use GemCraft's regular Save command to save the open desktop design. Disconnect in the same Tools panel to revoke access. Enabling it again generates a fresh connection code.
