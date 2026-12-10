//! Original Tetrad vector glyphs for signal-chain device blocks, authored on a 24 × 24 grid.
//!
//! No stock artwork or pixel measurements are used. Each glyph uses clean geometric primitives
//! (strokes, arcs, discs and dim accent layers) so it stays crisp at 16 px, 24 px and 32 px
//! while keeping rasterisation fast on the Cortex-A5.

use crate::icon::Icon;
use crate::raster::{Art, a, circle, disc, dot, fill, l, path, rect};

/// Design grid of the Tetrad device glyphs.
pub(crate) const GRID: f32 = 24.0;

/// Secondary tone for dim accent layers (reference curves, echo tails, harmony voices).
const DIM_TONE: f32 = 0.45;

/// The 24-grid vector art of a device block glyph, or `None` for non-device UI icons.
pub(crate) fn art(icon: Icon) -> Option<Art> {
    let art = match icon {
        // Amp head: rectangular chassis with top handle, control strip and three knobs.
        Icon::Amp => Art {
            ink: const {
                &[
                    path(&[
                        (2.5, 7.0),
                        (21.5, 7.0),
                        (21.5, 19.5),
                        (2.5, 19.5),
                        (2.5, 7.0),
                    ]),
                    path(&[(8.5, 7.0), (8.5, 4.5), (15.5, 4.5), (15.5, 7.0)]),
                    l(2.5, 13.0, 21.5, 13.0),
                    dot(6.5, 10.0),
                    dot(10.5, 10.0),
                    dot(14.5, 10.0),
                ]
            },
            dim: const { &[l(5.5, 16.2, 18.5, 16.2)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Combo amp: tall cabinet with top control strip and large speaker cone.
        Icon::ComboAmp => Art {
            ink: const {
                &[
                    path(&[
                        (3.5, 2.5),
                        (20.5, 2.5),
                        (20.5, 21.5),
                        (3.5, 21.5),
                        (3.5, 2.5),
                    ]),
                    l(3.5, 7.5, 20.5, 7.5),
                    dot(7.0, 5.0),
                    dot(11.0, 5.0),
                    circle(12.0, 14.5, 4.5),
                    disc(12.0, 14.5, 1.5),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Amp + cab stack capture: compact head over a speaker cab.
        Icon::NcAmpCab => Art {
            ink: const {
                &[
                    path(&[(4.5, 2.5), (19.5, 2.5), (19.5, 8.0), (4.5, 8.0), (4.5, 2.5)]),
                    dot(8.0, 5.2),
                    dot(12.0, 5.2),
                    path(&[
                        (3.5, 10.0),
                        (20.5, 10.0),
                        (20.5, 21.5),
                        (3.5, 21.5),
                        (3.5, 10.0),
                    ]),
                    circle(12.0, 15.8, 3.6),
                    disc(12.0, 15.8, 1.2),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Neural Capture: Tetrad node-graph emblem (central ring linked to four cardinal nodes).
        Icon::NeuralCapture => Art {
            ink: const {
                &[
                    circle(12.0, 12.0, 4.0),
                    disc(12.0, 12.0, 1.4),
                    disc(12.0, 3.5, 1.8),
                    disc(20.5, 12.0, 1.8),
                    disc(12.0, 20.5, 1.8),
                    disc(3.5, 12.0, 1.8),
                ]
            },
            dim: const {
                &[
                    l(12.0, 5.3, 12.0, 8.0),
                    l(16.0, 12.0, 18.7, 12.0),
                    l(12.0, 16.0, 12.0, 18.7),
                    l(5.3, 12.0, 8.0, 12.0),
                ]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // Captured stompbox pedal: compact vertical enclosure with knobs and footswitch.
        Icon::NcPedal => Art {
            ink: const {
                &[
                    path(&[
                        (5.5, 2.5),
                        (18.5, 2.5),
                        (18.5, 21.5),
                        (5.5, 21.5),
                        (5.5, 2.5),
                    ]),
                    dot(9.0, 6.5),
                    dot(15.0, 6.5),
                    circle(12.0, 15.5, 2.5),
                ]
            },
            dim: const { &[l(5.5, 10.5, 18.5, 10.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Speaker cabinet: square enclosure with two side-by-side speaker cones.
        Icon::Cab => Art {
            ink: const {
                &[
                    path(&[
                        (2.5, 4.5),
                        (21.5, 4.5),
                        (21.5, 19.5),
                        (2.5, 19.5),
                        (2.5, 4.5),
                    ]),
                    circle(7.8, 12.0, 3.4),
                    disc(7.8, 12.0, 1.1),
                    circle(16.2, 12.0, 3.4),
                    disc(16.2, 12.0, 1.1),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Overdrive: smooth soft-clipping S-curve transfer function.
        Icon::Overdrive => Art {
            ink: const {
                &[path(&[
                    (3.0, 18.5),
                    (6.5, 18.0),
                    (9.5, 15.5),
                    (12.0, 12.0),
                    (14.5, 8.5),
                    (17.5, 6.0),
                    (21.0, 5.5),
                ])]
            },
            dim: const { &[l(3.0, 12.0, 21.0, 12.0), l(12.0, 3.5, 12.0, 20.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Fuzz: hard-clipped square-topped wave over a dim center axis.
        Icon::Fuzz => Art {
            ink: const {
                &[path(&[
                    (2.5, 12.0),
                    (4.5, 5.5),
                    (10.0, 5.5),
                    (14.0, 18.5),
                    (19.5, 18.5),
                    (21.5, 12.0),
                ])]
            },
            dim: const { &[l(2.5, 12.0, 21.5, 12.0)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Delay: three echoing pulses stepping down in amplitude.
        Icon::Delay => Art {
            ink: const { &[rect(3.5, 4.0, 7.0, 20.0), rect(10.2, 8.5, 13.7, 20.0)] },
            dim: const { &[rect(17.0, 13.0, 20.5, 20.0)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Reverb: acoustic source radiating expanding reflection arcs.
        Icon::Reverb => Art {
            ink: const {
                &[
                    disc(5.0, 12.0, 2.2),
                    a(5.0, 12.0, 6.0, -48.0, 96.0),
                    a(5.0, 12.0, 10.0, -48.0, 96.0),
                ]
            },
            dim: const { &[a(5.0, 12.0, 14.0, -46.0, 92.0)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Compressor: 1:1 line bending at a threshold knee into a flat ratio.
        Icon::Compressor => Art {
            ink: const {
                &[
                    path(&[(3.5, 19.5), (12.0, 11.0), (20.5, 8.0)]),
                    disc(12.0, 11.0, 1.8),
                ]
            },
            dim: const {
                &[
                    path(&[(3.5, 4.0), (3.5, 19.5), (20.5, 19.5)]),
                    l(12.0, 11.0, 19.5, 3.5),
                ]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // Pitch: opposing up/down interval chevrons around a reference line.
        Icon::Pitch => Art {
            ink: const {
                &[
                    path(&[(6.5, 9.5), (12.0, 4.0), (17.5, 9.5)]),
                    l(12.0, 4.0, 12.0, 10.5),
                ]
            },
            dim: const {
                &[
                    path(&[(6.5, 14.5), (12.0, 20.0), (17.5, 14.5)]),
                    l(12.0, 13.5, 12.0, 20.0),
                ]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // Multivoicer: one primary voice fanning into stacked harmony lines.
        Icon::Multivoicer => Art {
            ink: const { &[l(3.0, 12.0, 21.0, 12.0), disc(20.0, 12.0, 1.6)] },
            dim: const {
                &[
                    path(&[(6.0, 12.0), (11.5, 6.0), (20.0, 6.0)]),
                    disc(20.0, 6.0, 1.5),
                    path(&[(6.0, 12.0), (11.5, 18.0), (20.0, 18.0)]),
                    disc(20.0, 18.0, 1.5),
                ]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // Modulation: dual phase-shifted LFO sine waves.
        Icon::Modulation => Art {
            ink: const {
                &[path(&[
                    (2.5, 12.0),
                    (5.0, 6.5),
                    (7.5, 5.5),
                    (10.0, 8.5),
                    (12.0, 12.0),
                    (14.0, 15.5),
                    (16.5, 18.5),
                    (19.0, 17.5),
                    (21.5, 12.0),
                ])]
            },
            dim: const {
                &[path(&[
                    (2.5, 12.0),
                    (5.0, 17.5),
                    (7.5, 18.5),
                    (10.0, 15.5),
                    (12.0, 12.0),
                    (14.0, 8.5),
                    (16.5, 5.5),
                    (19.0, 6.5),
                    (21.5, 12.0),
                ])]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // Morph: circle transforming into a diamond.
        Icon::Morph => Art {
            ink: const {
                &[
                    circle(8.0, 12.0, 4.8),
                    path(&[
                        (16.0, 6.5),
                        (21.5, 12.0),
                        (16.0, 17.5),
                        (10.5, 12.0),
                        (16.0, 6.5),
                    ]),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Freeze: 6-spoke crystal / snowflake.
        Icon::Freeze => Art::ink(
            const {
                &[
                    l(12.0, 3.0, 12.0, 21.0),
                    l(4.2, 7.5, 19.8, 16.5),
                    l(4.2, 16.5, 19.8, 7.5),
                    disc(12.0, 12.0, 2.0),
                ]
            },
        ),
        // Bit crusher: stepped staircase wave over a dim smooth reference.
        Icon::BitCrusher => Art {
            ink: const {
                &[path(&[
                    (2.5, 17.0),
                    (6.5, 17.0),
                    (6.5, 12.0),
                    (10.5, 12.0),
                    (10.5, 7.0),
                    (14.5, 7.0),
                    (14.5, 14.5),
                    (18.5, 14.5),
                    (18.5, 17.0),
                    (21.5, 17.0),
                ])]
            },
            dim: const { &[l(2.5, 19.5, 21.5, 4.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Synth: sawtooth oscillator waveform.
        Icon::Synth => Art::ink(
            const {
                &[path(&[
                    (2.5, 17.0),
                    (11.0, 6.5),
                    (11.0, 17.0),
                    (19.5, 6.5),
                    (19.5, 17.0),
                    (21.5, 14.5),
                ])]
            },
        ),
        // Filter: low-pass resonant response curve with cutoff bump.
        Icon::Filter => Art {
            ink: const {
                &[path(&[
                    (2.5, 11.5),
                    (10.0, 11.5),
                    (12.5, 7.0),
                    (14.5, 7.5),
                    (17.5, 15.0),
                    (21.0, 19.0),
                ])]
            },
            dim: const { &[l(2.5, 19.0, 21.5, 19.0)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // EQ: three vertical graphic-EQ fader tracks with staggered knobs.
        Icon::Eq => Art {
            ink: const {
                &[
                    disc(6.0, 8.0, 2.0),
                    disc(12.0, 15.5, 2.0),
                    disc(18.0, 10.5, 2.0),
                ]
            },
            dim: const {
                &[
                    l(6.0, 3.5, 6.0, 20.5),
                    l(12.0, 3.5, 12.0, 20.5),
                    l(18.0, 3.5, 18.0, 20.5),
                ]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // IR Loader: sharp Dirac impulse spike followed by damped reflections.
        Icon::IrLoader => Art {
            ink: const {
                &[
                    l(2.5, 15.5, 21.5, 15.5),
                    l(6.0, 4.0, 6.0, 15.5),
                    l(10.0, 8.5, 10.0, 18.5),
                    l(14.0, 11.5, 14.0, 17.5),
                    l(18.0, 13.5, 18.0, 16.5),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Wah: side-profile rocker pedal over a flat base.
        Icon::Wah => Art {
            ink: const {
                &[
                    l(3.5, 18.5, 20.5, 18.5),
                    path(&[
                        (4.5, 13.5),
                        (19.5, 6.5),
                        (20.5, 9.0),
                        (5.5, 16.0),
                        (4.5, 13.5),
                    ]),
                    l(12.0, 13.0, 12.0, 18.5),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // FX Loop: bidirectional loop arrows (send top, return bottom).
        Icon::FxLoop => Art::ink(
            const {
                &[
                    path(&[(5.0, 8.0), (19.0, 8.0)]),
                    fill(&[(19.5, 8.0), (15.5, 5.2), (15.5, 10.8)]),
                    path(&[(19.0, 16.0), (5.0, 16.0)]),
                    fill(&[(4.5, 16.0), (8.5, 13.2), (8.5, 18.8)]),
                    a(5.0, 12.0, 4.0, 180.0, 90.0),
                    a(19.0, 12.0, 4.0, 0.0, 90.0),
                ]
            },
        ),
        // FX Send: main bus with outgoing branch arrow.
        Icon::FxSend => Art {
            ink: const {
                &[
                    path(&[(3.5, 15.5), (11.5, 15.5), (11.5, 8.0), (18.5, 8.0)]),
                    fill(&[(20.5, 8.0), (16.5, 5.2), (16.5, 10.8)]),
                ]
            },
            dim: const { &[l(11.5, 15.5, 20.5, 15.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // FX Return: incoming arrow merging back into the main bus.
        Icon::FxReturn => Art {
            ink: const {
                &[
                    path(&[(5.5, 8.0), (12.5, 8.0), (12.5, 15.5), (20.5, 15.5)]),
                    fill(&[(20.5, 15.5), (16.5, 12.7), (16.5, 18.3)]),
                ]
            },
            dim: const { &[l(3.5, 15.5, 12.5, 15.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Looper: continuous circular loop arrow with central transport dot.
        Icon::LooperReels => Art {
            ink: const {
                &[
                    a(12.0, 12.0, 7.5, -60.0, 290.0),
                    fill(&[(17.5, 4.5), (13.0, 5.5), (16.5, 9.0)]),
                    disc(12.0, 12.0, 2.2),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Blend: overlapping dry/wet circles.
        Icon::Blend => Art {
            ink: const { &[circle(9.0, 12.0, 5.5)] },
            dim: const { &[circle(15.0, 12.0, 5.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Doubler: two parallel offset vertical signal bars (L/R stereo width).
        Icon::Doubler => Art {
            ink: const { &[rect(5.5, 4.5, 9.5, 19.5), rect(14.5, 4.5, 18.5, 19.5)] },
            dim: const { &[l(3.0, 12.0, 21.0, 12.0)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Utility: horizontal gain/level slider with centre zero tick.
        Icon::Utility => Art {
            ink: const {
                &[
                    l(3.5, 12.0, 20.5, 12.0),
                    disc(14.5, 12.0, 2.8),
                    l(3.5, 6.5, 9.5, 6.5),
                    l(3.5, 17.5, 17.5, 17.5),
                ]
            },
            dim: const { &[l(12.0, 4.5, 12.0, 19.5)] },
            tone: DIM_TONE,
            cut: &[],
        },
        // Multiple devices: two stacked block outlines.
        Icon::MultipleDevices => Art {
            ink: const {
                &[path(&[
                    (3.0, 7.5),
                    (16.0, 7.5),
                    (16.0, 20.5),
                    (3.0, 20.5),
                    (3.0, 7.5),
                ])]
            },
            dim: const {
                &[path(&[
                    (8.0, 7.5),
                    (8.0, 3.5),
                    (21.0, 3.5),
                    (21.0, 16.5),
                    (16.0, 16.5),
                ])]
            },
            tone: DIM_TONE,
            cut: &[],
        },
        // Sidechain source: rounded node sending an arrow out to the right.
        Icon::SidechainSource => Art {
            ink: const {
                &[
                    disc(7.5, 12.0, 3.5),
                    l(11.0, 12.0, 19.5, 12.0),
                    fill(&[(21.0, 12.0), (17.0, 9.0), (17.0, 15.0)]),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        // Sidechain sink: arrow entering a target ring on the right.
        Icon::SidechainSink => Art {
            ink: const {
                &[
                    l(3.0, 12.0, 11.5, 12.0),
                    fill(&[(13.0, 12.0), (9.0, 9.0), (9.0, 15.0)]),
                    circle(17.0, 12.0, 3.8),
                ]
            },
            dim: &[],
            tone: DIM_TONE,
            cut: &[],
        },
        _ => return None,
    };
    Some(art)
}
