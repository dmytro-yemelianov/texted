//! Authored centreline gestures informed by the supplied Ukrainian copybook.
//! Each inner vector is one pen-down stroke. Outgoing joins are separate ink.
use super::Point;
pub(super) fn body(ch: char) -> Option<Vec<Vec<Point>>> {
    let oval = vec![
        [0.76, 0.18],
        [0.49, 0.03],
        [0.22, 0.24],
        [0.16, 0.68],
        [0.34, 0.97],
        [0.63, 0.87],
        [0.78, 0.49],
        [0.76, 0.18],
    ];
    Some(match ch {
        'о' => vec![oval],
        'О' => vec![oval
            .into_iter()
            .map(|[x, y]| [x, 1. + (y - 1.) * 1.5])
            .collect()],
        'р' => vec![vec![
            [0.27, 0.08],
            [0.13, 1.65],
            [0.24, 0.55],
            [0.38, 0.14],
            [0.61, 0.08],
            [0.77, 0.29],
            [0.69, 0.84],
            [0.83, 1.],
            [1., 1.],
        ]],
        'б' => vec![vec![
            [0.62, 0.26],
            [0.4, 0.12],
            [0.18, 0.32],
            [0.11, 0.72],
            [0.29, 0.98],
            [0.55, 0.84],
            [0.65, 0.49],
            [0.62, 0.26],
            [0.77, -0.35],
            [0.87, -0.51],
            [1., -0.51],
        ]],
        'в' => vec![vec![
            [0.28, 0.75],
            [0.52, -0.4],
            [0.72, -0.55],
            [0.81, -0.36],
            [0.66, -0.02],
            [0.28, 0.75],
            [0.33, 0.96],
            [0.61, 0.95],
            [0.78, 0.71],
            [0.69, 0.49],
            [0.46, 0.49],
            [0.28, 0.75],
        ]],
        'ь' => vec![vec![
            [0.32, 0.07],
            [0.18, 0.76],
            [0.3, 0.97],
            [0.64, 0.9],
            [0.78, 0.68],
            [0.66, 0.5],
            [0.37, 0.55],
            [0.18, 0.76],
        ]],
        'Е' => vec![vec![
            [0.79, -0.39],
            [0.64, -0.57],
            [0.36, -0.5],
            [0.23, -0.17],
            [0.38, 0.16],
            [0.61, 0.2],
            [0.38, 0.16],
            [0.18, 0.46],
            [0.17, 0.76],
            [0.4, 0.98],
            [0.72, 0.85],
            [1., 1.],
        ]],
        'Н' => vec![
            vec![
                [0.03, -0.31],
                [0.38, -0.5],
                [0.2, 0.83],
                [0.12, 1.],
                [0.03, 0.92],
            ],
            vec![
                [0.18, 0.35],
                [0.48, 0.24],
                [0.82, -0.12],
                [0.87, -0.45],
                [0.72, -0.48],
                [0.66, -0.17],
                [0.57, 0.84],
                [0.72, 1.],
                [1., 1.],
            ],
        ],
        'П' => vec![
            vec![[0.31, -0.49], [0.18, 0.75], [0.08, 0.98], [0., 0.91]],
            vec![
                [0.03, -0.24],
                [0.07, -0.46],
                [0.3, -0.5],
                [0.78, -0.49],
                [0.65, 0.82],
                [0.8, 1.],
                [1., 1.],
            ],
        ],
        'Т' => vec![
            vec![[0.27, -0.49], [0.16, 0.75], [0.08, 0.98], [0., 0.91]],
            vec![[0.55, -0.5], [0.4, 1.]],
            vec![
                [0.03, -0.24],
                [0.07, -0.46],
                [0.3, -0.5],
                [0.9, -0.5],
                [0.77, 0.84],
                [0.9, 1.],
                [1., 1.],
            ],
        ],
        _ => return None,
    })
}
pub(super) fn has_exit(ch: char) -> bool {
    matches!(ch, 'о' | 'О' | 'в' | 'ь' | 'б')
}
/// Entry families from the specimen's оо/оя, в/ь contextual forms.
/// Unspecified pairs retain the established baseline entry.
pub(super) fn level(previous: char, next: char) -> f32 {
    if matches!(next, 'л' | 'м' | 'я' | 'Л' | 'М' | 'Я') {
        return 1.;
    }
    match previous {
        'о' | 'О' => 0.2,
        'в' | 'ь' => 0.55,
        _ => 1.,
    }
}
pub(super) fn enter(ch: char, strokes: &mut [Vec<Point>], level: f32) {
    let prefix = match ch {
        'о' => vec![[0., level], [0.18, 0.4], [0.49, 0.03]],
        'О' => vec![[0., level], [0.18, 0.1], [0.49, -0.455]],
        'б' => vec![[0., level], [0.18, 0.32], [0.4, 0.12]],
        _ => vec![[0., level]],
    };
    strokes[0].splice(0..0, prefix);
}
pub(super) fn exit(ch: char, next: char) -> Option<Vec<Vec<Point>>> {
    let height = level(ch, next);
    let low = height == 1.;
    Some(match ch {
        'о' | 'О' => {
            let scale = |y| if ch == 'О' { 1. + (y - 1.) * 1.5 } else { y };
            vec![if low {
                vec![
                    [0.76, scale(0.18)],
                    [0.78, scale(0.49)],
                    [0.63, scale(0.87)],
                    [0.78, 1.],
                    [1., 1.],
                ]
            } else {
                vec![[0.76, scale(0.18)], [0.87, scale(0.26)], [1., height]]
            }]
        }
        'в' => vec![vec![
            [0.28, 0.75],
            [0.33, 0.96],
            [0.61, 0.95],
            [0.78, 0.71],
            [0.88, if low { 0.98 } else { 0.55 }],
            [1., height],
        ]],
        'ь' => vec![vec![
            [0.18, 0.76],
            [0.3, 0.97],
            [0.64, 0.9],
            [0.78, 0.68],
            [0.88, if low { 0.98 } else { 0.55 }],
            [1., height],
        ]],
        // A singleton anchors the lift from the finished upper flag: no ink
        // bridges the flag to the oval. Plan::traced hides the nib during travel.
        'б' => vec![
            vec![[1., -0.51]],
            vec![[0.55, 0.84], [0.76, 0.98], [1., 1.]],
        ],
        _ => return None,
    })
}
