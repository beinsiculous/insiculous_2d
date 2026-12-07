-- Generates crates/engine_core/fixtures/aseprite/ test and reference fixtures.
-- Run from insiculous_2d/:
--   aseprite -b --script crates/engine_core/fixtures/aseprite/make_fixture.lua

local fixture_dir = "crates/engine_core/fixtures/aseprite/"

local function fill_rect(image, x0, y0, x1, y1, color)
    for y = y0, y1 do
        for x = x0, x1 do
            image:drawPixel(x, y, color)
        end
    end
end

-- 1. two_layers.aseprite: 16x16 indexed, two layers, three frames (one linked), two tags (looping + once).
do
    local spr = Sprite(16, 16, ColorMode.INDEXED)
    local pal = spr.palettes[1]
    pal:resize(4)
    pal:setColor(0, Color{r=0, g=0, b=0, a=0})
    pal:setColor(1, Color{r=245, g=242, b=250, a=255})
    pal:setColor(2, Color{r=20, g=16, b=31, a=255})
    pal:setColor(3, Color{r=212, g=160, b=48, a=255})

    local base_layer = spr.layers[1]
    base_layer.name = "base"
    local overlay_layer = spr:newLayer()
    overlay_layer.name = "overlay"

    -- Frame 1: base square (color 1), overlay small inner square (color 3)
    local f1 = spr.frames[1]
    f1.duration = 0.1
    local base_c1 = spr:newCel(base_layer, f1)
    fill_rect(base_c1.image, 2, 2, 13, 13, 1)
    local over_c1 = spr:newCel(overlay_layer, f1)
    fill_rect(over_c1.image, 5, 5, 10, 10, 3)

    -- Frame 2: base dark square (color 2), overlay hollow ring (color 1)
    local f2 = spr:newEmptyFrame()
    f2.duration = 0.1
    local base_c2 = spr:newCel(base_layer, f2)
    fill_rect(base_c2.image, 3, 3, 12, 12, 2)
    local over_c2 = spr:newCel(overlay_layer, f2)
    fill_rect(over_c2.image, 6, 6, 9, 9, 1)

    -- Frame 3: reuse frame 1 base image, overlay shifted cel (different duration for second tag)
    local f3 = spr:newEmptyFrame()
    f3.duration = 0.2
    -- Link frame 3 base cel to frame 1 base cel via Aseprite range selection
    app.range.layers = { base_layer }
    app.range.frames = { f1, f3 }
    app.command.LinkCels()
    app.range:clear()

    local over_c3 = spr:newCel(overlay_layer, f3)
    fill_rect(over_c3.image, 4, 4, 7, 7, 2)

    local idle_tag = spr:newTag(1, 2)
    idle_tag.name = "idle"
    idle_tag.repeats = 0

    local hit_tag = spr:newTag(3, 3)
    hit_tag.name = "hit"
    hit_tag.repeats = 1

    spr:saveCopyAs(fixture_dir .. "two_layers.aseprite")
    spr:close()
end

-- 2. ref_group_opacity.aseprite: group layer with opacity < 255 (refused by engine).
do
    local spr = Sprite(16, 16, ColorMode.RGB)
    local child = spr.layers[1]
    child.name = "child"
    local group = spr:newGroup()
    group.name = "faded_group"
    group.opacity = 128
    child.parent = group

    spr.frames[1].duration = 0.1
    local cel = spr:newCel(child, spr.frames[1])
    fill_rect(cel.image, 2, 2, 13, 13, Color{r=220, g=80, b=60, a=255})

    spr:saveCopyAs(fixture_dir .. "ref_group_opacity.aseprite")
    spr:close()
end

-- 3. ref_z_index.aseprite: cel with nonzero z-index (refused by engine).
do
    local spr = Sprite(16, 16, ColorMode.RGB)
    local lower = spr.layers[1]
    lower.name = "lower"
    local upper = spr:newLayer()
    upper.name = "upper"

    spr.frames[1].duration = 0.1
    local c1 = spr:newCel(lower, spr.frames[1])
    fill_rect(c1.image, 2, 2, 11, 11, Color{r=40, g=120, b=220, a=255})
    c1.zIndex = 2
    local c2 = spr:newCel(upper, spr.frames[1])
    fill_rect(c2.image, 5, 5, 13, 13, Color{r=240, g=200, b=50, a=255})

    spr:saveCopyAs(fixture_dir .. "ref_z_index.aseprite")
    spr:close()
end

-- 4. ref_indexed_background.aseprite: indexed sprite with background layer using transparent index 0 and partial-alpha palette entry.
do
    local spr = Sprite(16, 16, ColorMode.INDEXED)
    local pal = spr.palettes[1]
    pal:resize(4)
    pal:setColor(0, Color{r=40, g=80, b=160, a=255})
    pal:setColor(1, Color{r=245, g=242, b=250, a=255})
    pal:setColor(2, Color{r=212, g=160, b=48, a=255})
    pal:setColor(3, Color{r=0, g=0, b=255, a=128})
    spr.transparentColor = 0

    local bg = spr.layers[1]
    bg.name = "bg"
    spr.frames[1].duration = 0.1
    local bg_cel = spr:newCel(bg, spr.frames[1])
    fill_rect(bg_cel.image, 0, 0, 15, 15, 0)
    fill_rect(bg_cel.image, 0, 0, 3, 3, 3)
    fill_rect(bg_cel.image, 2, 2, 13, 13, 1)
    app.activeLayer = bg
    app.command.BackgroundFromLayer()

    local fg = spr:newLayer()
    fg.name = "fg"
    local fg_cel = spr:newCel(fg, spr.frames[1])
    fill_rect(fg_cel.image, 5, 5, 10, 10, 2)

    local idle = spr:newTag(1, 1)
    idle.name = "idle"
    idle.repeats = 0

    spr:saveCopyAs(fixture_dir .. "ref_indexed_background.aseprite")
    spr:close()
end

-- 5. ref_indexed_palette_alpha.aseprite: overlapping indexed layers where upper palette entry has alpha 128.
do
    local spr = Sprite(16, 16, ColorMode.INDEXED)
    local pal = spr.palettes[1]
    pal:resize(3)
    pal:setColor(0, Color{r=0, g=0, b=0, a=0})
    pal:setColor(1, Color{r=220, g=40, b=40, a=255})
    pal:setColor(2, Color{r=0, g=0, b=255, a=128})
    spr.transparentColor = 0

    local lower = spr.layers[1]
    lower.name = "lower"
    spr.frames[1].duration = 0.1
    local lower_cel = spr:newCel(lower, spr.frames[1])
    fill_rect(lower_cel.image, 2, 2, 13, 13, 1)

    local upper = spr:newLayer()
    upper.name = "upper"
    local upper_cel = spr:newCel(upper, spr.frames[1])
    fill_rect(upper_cel.image, 5, 5, 10, 10, 2)

    local idle = spr:newTag(1, 1)
    idle.name = "idle"
    idle.repeats = 0

    spr:saveCopyAs(fixture_dir .. "ref_indexed_palette_alpha.aseprite")
    spr:close()
end

-- 6. ref_rgba_blend.aseprite: overlapping RGBA layers exercising integer truncation, translucent backdrops, and layer opacity.
do
    local spr = Sprite(16, 16, ColorMode.RGB)
    spr.frames[1].duration = 0.1

    local bottom = spr.layers[1]
    bottom.name = "bottom"
    local bottom_cel = spr:newCel(bottom, spr.frames[1])
    fill_rect(bottom_cel.image, 0, 0, 7, 7, Color{r=40, g=80, b=160, a=255})
    fill_rect(bottom_cel.image, 8, 0, 15, 7, Color{r=41, g=81, b=161, a=255})
    fill_rect(bottom_cel.image, 0, 8, 7, 15, Color{r=30, g=90, b=200, a=120})
    fill_rect(bottom_cel.image, 8, 8, 15, 15, Color{r=50, g=100, b=150, a=255})

    local top = spr:newLayer()
    top.name = "top"
    local top_cel = spr:newCel(top, spr.frames[1])
    fill_rect(top_cel.image, 0, 0, 7, 7, Color{r=41, g=81, b=161, a=128})
    fill_rect(top_cel.image, 8, 0, 15, 7, Color{r=40, g=80, b=160, a=128})
    fill_rect(top_cel.image, 0, 8, 7, 15, Color{r=200, g=50, b=40, a=140})

    local veil = spr:newLayer()
    veil.name = "veil"
    veil.opacity = 180
    local veil_cel = spr:newCel(veil, spr.frames[1])
    veil_cel.opacity = 200
    fill_rect(veil_cel.image, 8, 8, 15, 15, Color{r=210, g=20, b=80, a=190})

    local idle = spr:newTag(1, 1)
    idle.name = "idle"
    idle.repeats = 0

    spr:saveCopyAs(fixture_dir .. "ref_rgba_blend.aseprite")
    spr:close()
end
