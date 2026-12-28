# The color window

**Why.** The results of a serious photo editor from one small window that stays simple and joyful
to use. Not a grading suite.

**Not planned:** masks, node graphs, walls of scopes, developing camera raw files.

## Ways considered

- *Repair only:* no clipping between steps and better color math, with the old controls. Too little.
- **Photo grading:** the repair, plus the controls below. Chosen.
- *Full suite:* also masks, scopes and LUT files. Too much for this program.

## Steps, all done

1. **Repair and Basic tab.** Nothing is cut off between steps; only the final result is limited to
   what a file can hold. Exposure and white balance work on light, saturation and hue in Oklab,
   where they leave the brightness alone. Exposure replaces Brightness; Warmth and Tint replace the
   Red, Green and Blue sliders; Gamma stays in Levels.
2. **Color tab.** Wheels for shadows, midtones and highlights. Hue, saturation and brightness for
   each of eight colors, as xv's hue remapping did in its way.
   The wheels move black (shadows), white (highlights) or neither (midtones), so they do more than
   Highlights and Shadows in the Basic tab, which leave both ends alone. The wheels and the eight
   colors come after the Basic tab and before Levels.
3. **Looks.** Copy the colors of one picture to others, and keep them under a name. A look is
   everything set in the color window, sharpening and blur included, without exceptions to remember.
   One text file for each, so that they can be shared; a file with an unknown setting is refused
   and not half used.

## Rules

- A control at 0 changes nothing, exactly, not even by rounding.
- Gray stays gray unless a control is there to tint it. The eight colors leave nearly gray pixels
  alone, whose hue is mostly noise.
- A brighter input never comes out darker than a darker one (curves and negatives aside).
- Colors are computed for each pixel on its own, so that every zoom level and the saved file agree.
  Highlights and Shadows are therefore the same everywhere in the picture and do not adapt to
  the surroundings.
- Pictures need not match pxv at the same settings.
