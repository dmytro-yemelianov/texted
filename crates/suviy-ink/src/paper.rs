//! A sheet of paper and how it looks.
use crate::{
    backing::Backing,
    plane::{rows, Plane},
    random::Random,
};

/// What a sheet is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stock {
    /// How far its hills rise, from hardly at all, 0, to those of watercolour paper, 1.
    pub rough: f32,
    /// How broad its hills are, in millimetres.
    pub tooth: f32,
    /// How plainly single fibres lie on it, from 0 to 1.
    pub fibres: f32,
    /// How uneven the pulp is when held against the light, from 0 to 1.
    pub clouds: f32,
    /// How deep a pen presses into it, from 0 to 1, when more of it lies under.
    pub soft: f32,
    /// How fast ink soaks into it and creeps along its fibres: 0 for paper with much size, 1
    /// for blotting paper.
    pub thirst: f32,
    /// Specks of wood left in the pulp, to a square centimetre.
    pub specks: f32,
    pub colour: [u8; 3],
}
impl Stock {
    /// A school notebook: smooth enough, a little warm.
    pub const NOTEBOOK: Self = Self {
        rough: 0.4,
        tooth: 0.06,
        fibres: 0.6,
        clouds: 0.5,
        soft: 0.6,
        thirst: 0.2,
        specks: 0.,
        colour: [250, 248, 241],
    };
    /// Paper for printers: whiter, more even.
    pub const OFFICE: Self = Self {
        rough: 0.28,
        tooth: 0.05,
        fibres: 0.5,
        clouds: 0.3,
        soft: 0.45,
        thirst: 0.3,
        specks: 0.,
        colour: [252, 252, 253],
    };
    /// Coated paper of a magazine: a pencil slides over it and a ball finds little hold.
    pub const GLOSSY: Self = Self {
        rough: 0.07,
        tooth: 0.04,
        fibres: 0.05,
        clouds: 0.1,
        soft: 0.25,
        thirst: 0.04,
        specks: 0.,
        colour: [253, 253, 251],
    };
    /// Heavy paper for drawing, with a tooth that takes graphite.
    pub const DRAWING: Self = Self {
        rough: 0.75,
        tooth: 0.13,
        fibres: 0.25,
        clouds: 0.4,
        soft: 0.8,
        thirst: 0.35,
        specks: 0.,
        colour: [248, 245, 235],
    };
    /// Newsprint: grey, loose, with splinters of wood.
    pub const NEWSPRINT: Self = Self {
        rough: 0.55,
        tooth: 0.08,
        fibres: 1.,
        clouds: 1.,
        soft: 1.,
        thirst: 0.95,
        specks: 5.,
        colour: [226, 219, 203],
    };
    /// Brown wrapping paper.
    pub const KRAFT: Self = Self {
        rough: 0.6,
        tooth: 0.09,
        fibres: 1.,
        clouds: 0.8,
        soft: 0.6,
        thirst: 0.6,
        specks: 9.,
        colour: [196, 160, 118],
    };
    pub const ALL: [(&'static str, Self); 6] = [
        ("notebook", Self::NOTEBOOK),
        ("office", Self::OFFICE),
        ("glossy", Self::GLOSSY),
        ("drawing", Self::DRAWING),
        ("newsprint", Self::NEWSPRINT),
        ("kraft", Self::KRAFT),
    ];
    /// How far the relief spreads around its middle.
    pub(crate) fn spread(&self) -> f32 {
        0.04 + 0.3 * self.rough
    }
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|s| s.1)
    }
}
impl Default for Stock {
    fn default() -> Self {
        Self::NOTEBOOK
    }
}
/// Something with a colour that lies on the sheet, 1 where it covers as it should.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub colour: [u8; 3],
    pub plane: Plane,
    /// How much it shines against the light.
    pub sheen: f32,
    /// How well a rubber takes it off: 1 for graphite, 0 if not at all.
    pub comes_off: f32,
    /// It came with the paper.
    pub paper: bool,
}
#[derive(Clone, Debug)]
pub struct Sheet {
    /// Points to a millimetre.
    pub(crate) scale: f32,
    pub(crate) seed: u32,
    pub(crate) stock: Stock,
    /// How high the fibres lie, around 0.5 and mostly from 0 to 1.
    pub(crate) relief: Plane,
    /// How deep a ball has pressed them.
    pub(crate) pressed: Plane,
    pub(crate) backing: Backing,
    /// The hills of what it lies on, as far as they come through, and dents from the page above.
    pub(crate) under: Option<Plane>,
    pub(crate) layers: Vec<Layer>,
}
impl Sheet {
    /// More points would not fit the memory of many computers.
    pub const MOST: usize = 40_000_000;

    /// A clean sheet, `width` by `height` millimetres, with `dpi` points to an inch.
    pub fn new(width: f32, height: f32, dpi: f32, stock: Stock, seed: u32) -> Result<Self, String> {
        let scale = dpi / 25.4;
        if !(width > 0. && height > 0. && (200. ..=2400.).contains(&dpi)) {
            return Err("a sheet needs a size and 200 to 2400 dpi".into());
        }
        let shares = [
            stock.rough,
            stock.fibres,
            stock.clouds,
            stock.soft,
            stock.thirst,
        ];
        if !shares.iter().all(|s| (0. ..=1.).contains(s))
            || !(0.02..=0.5).contains(&stock.tooth)
            || !(0. ..=100.).contains(&stock.specks)
        {
            return Err("there is no such paper".into());
        }
        let [w, h] = [width, height].map(|v| f64::from((v * scale).ceil()));
        if w * h > Self::MOST as f64 {
            let fits = (Self::MOST as f32 / (width * height)).sqrt() * 25.4;
            return Err(format!(
                "the sheet has too many points; {:.0} dpi would do",
                (fits / 50.).floor() * 50.
            ));
        }
        let (w, h) = (w as usize, h as usize);
        let mut sheet = Self {
            scale,
            seed,
            stock,
            relief: relief(w, h, scale, stock, seed),
            pressed: Plane::new(w, h),
            backing: Backing::SHEETS,
            under: None,
            layers: vec![],
        };
        if stock.specks > 0. {
            sheet.speck();
        }
        Ok(sheet)
    }
    /// Puts the sheet on something, before anyone writes on it and before it takes dents.
    pub fn lay_on(&mut self, backing: Backing) -> Result<(), String> {
        let fits = |v: f32, most: f32| (0. ..=most).contains(&v);
        if !fits(backing.give, 3.) || !fits(backing.broad, 2.) || !fits(backing.grain, 1.) {
            return Err("nothing like that can lie under a sheet".into());
        }
        self.backing = backing;
        self.under = backing.hills(self.size(), self.scale, self.seed);
        Ok(())
    }
    /// How far a pen sinks in here: about 0.6 for a notebook.
    pub(crate) fn give(&self) -> f32 {
        (self.stock.soft * self.backing.give).min(1.4)
    }
    /// Takes the dents of a sheet that lay on this one while it was written on.
    pub fn take_dents(&mut self, above: &Self) -> Result<(), String> {
        if above.size() != self.size() {
            return Err("the sheets differ in size".into());
        }
        let mut dents = above.dents();
        let (width, share) = (self.pressed.width, 0.75 * above.give().min(1.));
        rows(&mut dents.at, width, |_, row| {
            row.iter_mut().for_each(|v| *v = (*v * share).max(0.));
        });
        self.pressed.add(&dents);
        // A tool passes over a dent as over a hollow.
        rows(&mut dents.at, width, |_, row| {
            row.iter_mut().for_each(|v| *v *= -1.1);
        });
        match &mut self.under {
            Some(under) => under.add(&dents),
            None => self.under = Some(dents),
        }
        Ok(())
    }
    /// The shape of the sheet around the lines: broader than they are if it lies soft, with the
    /// paper pushed up beside them.
    fn dents(&self) -> Plane {
        let sigma = (self.backing.broad * self.scale).max(0.5);
        let mut near = self.pressed.clone();
        near.smooth(sigma, true);
        let mut far = near.clone();
        far.smooth(1.6 * sigma, true);
        let width = near.width;
        rows(&mut near.at, width, |y, row| {
            let far = &far.at[y * width..][..width];
            row.iter_mut()
                .zip(far)
                .for_each(|(v, f)| *v = 1.7 * *v - 0.6 * f);
        });
        near
    }
    /// Splinters of wood, short and brown.
    fn speck(&mut self) {
        let layer = self.layer([126, 98, 66], 0., 0.);
        self.layers[layer].paper = true;
        let [width, height] = self.size();
        let mut chance = Random::new(u64::from(self.seed) << 8 | 3);
        let area = (width * height) as f32 / (self.scale * self.scale) / 100.;
        let plane = &mut self.layers[layer].plane;
        for _ in 0..(area * self.stock.specks).round() as usize {
            let (mut x, mut y) = (
                chance.within(0., width as f32),
                chance.within(0., height as f32),
            );
            let way = 0.9 * chance.normal();
            let long = (self.scale * chance.within(0.15, 0.9)) as usize;
            let (half, dark) = (
                self.scale * chance.within(0.012, 0.035),
                chance.within(0.3, 0.9),
            );
            for _ in 0..long {
                x += way.cos();
                y += way.sin();
                crate::pencil::disc(width, height, x, y, half.max(0.6), |at, _, _| {
                    plane.at[at] = plane.at[at].max(dark);
                });
            }
        }
    }
    pub fn size(&self) -> [usize; 2] {
        [self.relief.width, self.relief.height]
    }
    /// The layer of a colour, new if there is none on top yet.
    pub(crate) fn layer(&mut self, colour: [u8; 3], sheen: f32, comes_off: f32) -> usize {
        let [w, h] = self.size();
        let known = |l: &Layer| !l.paper && l.colour == colour && l.sheen == sheen;
        self.layers.iter().position(known).unwrap_or_else(|| {
            let plane = Plane::new(w, h);
            self.layers.push(Layer {
                colour,
                plane,
                sheen,
                comes_off,
                paper: false,
            });
            self.layers.len() - 1
        })
    }
    /// Prints straight lines, from `x`, `y` to `x`, `y`, as notebooks have them.
    pub fn print(&mut self, lines: &[[f32; 4]], width: f32, colour: [u8; 3]) {
        let layer = self.layer(colour, 0., 0.04);
        let (scale, relief) = (self.scale, &self.relief);
        let plane = &mut self.layers[layer].plane;
        let half = width * scale / 2.;
        for line in lines {
            let [x, y, to_x, to_y] = line.map(|v| v * scale);
            let long = (to_x - x).hypot(to_y - y).max(1e-3);
            let way = [(to_x - x) / long, (to_y - y) / long];
            let (left, right) = (x.min(to_x) - half - 1., x.max(to_x) + half + 1.);
            let (top, foot) = (y.min(to_y) - half - 1., y.max(to_y) + half + 1.);
            let lines = top.max(0.) as usize..(foot.max(0.) as usize + 1).min(plane.height);
            for j in lines {
                for i in left.max(0.) as usize..(right.max(0.) as usize + 1).min(plane.width) {
                    let (dx, dy) = (i as f32 + 0.5 - x, j as f32 + 0.5 - y);
                    let along = dx * way[0] + dy * way[1];
                    let off = (dx * way[1] - dy * way[0]).abs();
                    let ends = along.min(long - along).min(0.);
                    let cover = (half + 0.5 - off + ends).clamp(0., 1.);
                    let at = j * plane.width + i;
                    // Thin ink of a printer's roller misses the hollows.
                    let takes = (0.55 + 0.9 * relief.at[at]).clamp(0.3, 1.);
                    plane.at[at] = plane.at[at].max(cover * takes);
                }
            }
        }
    }
    /// What was written and printed without the paper, as rows of red, green, blue and how much
    /// each point covers: to lay over a picture of a form, or to print on paper that is real.
    pub fn ink(&self) -> Vec<u8> {
        let [width, height] = self.size();
        let layers: Vec<_> = self.layers.iter().filter(|l| !l.paper).collect();
        let mut out = vec![0; width * height * 4];
        rows(&mut out, width * 4, |y, row| {
            for (x, out) in row.chunks_exact_mut(4).enumerate() {
                let mut through = [0f32; 3];
                for layer in &layers {
                    let ink = layer.plane.at[y * width + x];
                    if ink > 0. {
                        let dark = |i: usize| -(f32::from(layer.colour[i]).max(1.) / 255.).ln();
                        (0..3).for_each(|i| through[i] += ink * dark(i));
                    }
                }
                // Over white this gives the colour that the ink lets through.
                let left = through.map(|v| (-v).exp());
                let cover = 1. - left.iter().fold(1., |a: f32, &b| a.min(b));
                if cover < 0.002 {
                    continue;
                }
                for i in 0..3 {
                    out[i] = (255. * (left[i] - 1. + cover) / cover).round() as u8;
                }
                out[3] = (255. * cover).round() as u8;
            }
        });
        out
    }
    /// How dark each point is against one well covered with the ink written there, from 0 to 1:
    /// to paint the writing in another colour.
    pub fn depth(&self) -> Vec<f32> {
        let layers: Vec<_> = self.layers.iter().filter(|l| !l.paper).collect();
        let light = |[r, g, b]: [f32; 3]| (r + g + b) / 3.;
        let full = layers.iter().map(|l| light(l.colour.map(f32::from)) / 255.);
        let full = (1. - full.fold(1., f32::min)).max(0.05);
        let mut out = vec![0.; self.pressed.at.len()];
        let [width, _] = self.size();
        rows(&mut out, width, |y, row| {
            for (x, out) in row.iter_mut().enumerate() {
                let mut through = [0f32; 3];
                for layer in &layers {
                    let ink = layer.plane.at[y * width + x];
                    if ink > 0. {
                        let dark = |i: usize| -(f32::from(layer.colour[i]).max(1.) / 255.).ln();
                        (0..3).for_each(|i| through[i] += ink * dark(i));
                    }
                }
                *out = ((1. - light(through.map(|v| (-v).exp()))) / full).min(1.);
            }
        });
        out
    }
    /// The sheet in the light of a lamp at the top left, as rows of red, green and blue.
    pub fn picture(&self) -> Vec<u8> {
        let [width, height] = self.size();
        // How dark a full layer makes each colour.
        let dark: Vec<_> = self
            .layers
            .iter()
            .map(|l| l.colour.map(|c| -(f32::from(c).max(1.) / 255.).ln()))
            .collect();
        // The spread of the relief already has how rough the paper is.
        let steep = 0.2 * self.scale / 47.;
        let (dents, deep) = (self.dents(), 1.7 * self.give());
        let high = |x: usize, y: usize| {
            let at = y * width + x;
            self.relief.at[at] * steep - deep * dents.at[at]
        };
        let mut out = vec![0; width * height * 3];
        rows(&mut out, width * 3, |y, row| {
            let (above, below) = (y.saturating_sub(1), (y + 1).min(height - 1));
            for (x, out) in row.chunks_exact_mut(3).enumerate() {
                let (left, right) = (x.saturating_sub(1), (x + 1).min(width - 1));
                let slope = high(right, y) - high(left, y) + high(x, below) - high(x, above);
                let light = (1. + 0.5 * slope).clamp(0.72, 1.02);
                let mut through = [0f32; 3];
                let mut shine = 0.;
                for (layer, dark) in self.layers.iter().zip(&dark) {
                    let ink = layer.plane.at[y * width + x];
                    if ink > 0. {
                        (0..3).for_each(|i| through[i] += ink * dark[i]);
                        shine += layer.sheen * ink.min(1.3) * (0.5 + 1.5 * slope).clamp(0., 1.);
                    }
                }
                let clean = through == [0.; 3];
                for ((out, paper), through) in out.iter_mut().zip(&self.stock.colour).zip(through) {
                    let paper = f32::from(*paper) * light;
                    let ink = if clean { 1. } else { (-through).exp() };
                    *out = (paper * ink + 34. * shine).clamp(0., 255.) as u8;
                }
            }
        });
        out
    }
}
/// Fibres over one another, with fine dust between them and slow clouds of thicker pulp.
fn relief(width: usize, height: usize, scale: f32, stock: Stock, seed: u32) -> Plane {
    /// Fibres to a square millimetre.
    const FIBRES: f32 = 22.;
    /// Rows laid by one core at a time; a fibre is laid by all whose rows it may cross.
    const BAND: usize = 256;
    let seed = u64::from(seed) << 8;
    let mut all = Plane::new(width, height);
    let count = (FIBRES * (width * height) as f32 / (scale * scale)).ceil() as u64;
    // The last band is short, but bands must be alike.
    all.at.resize(width * height.next_multiple_of(BAND), 0.);
    rows(&mut all.at, width * BAND, |band, part| {
        let top = (band * BAND) as f32;
        let foot = top + BAND as f32;
        for one in 0..count {
            let mut chance = Random::of(seed | 1, one);
            let long = chance.within(0.8, 2.5) * scale;
            let mut y = chance.within(-long, height as f32 + long) - top;
            if y + long < 0. || y - long > foot - top {
                continue;
            }
            let mut x = chance.within(-long, width as f32 + long);
            // More of them lie the way the paper ran through the machine.
            let mut way = 0.9 * chance.normal();
            let high = chance.within(0.5, 1.) * scale / 47.;
            let bend = 0.004 * chance.normal() / scale * 47.;
            for _ in 0..(long / 0.7) as usize {
                way += bend + 0.006 * chance.normal();
                x += 0.7 * way.cos();
                y += 0.7 * way.sin();
                if x >= 0. && y >= 0. && x < width as f32 && y < BAND as f32 {
                    part[y as usize * width + x as usize] += high;
                }
            }
        }
    });
    all.at.truncate(width * height);
    all.blur((0.016 * scale).max(0.5));
    all.level(0., 0.25 + 1.2 * stock.fibres);
    let (fine, tooth) = ((0.026, 0.4), (stock.tooth, 0.8));
    for (i, (sigma, share)) in [fine, tooth, (0.3, 0.8 * stock.clouds)]
        .into_iter()
        .enumerate()
    {
        let sigma = (sigma * scale).max(0.5);
        let mut noise = Plane::noise(width, height, sigma, seed | (4 + i as u64));
        noise.level(0., share);
        all.add(&noise);
    }
    all.level(0.5, stock.spread());
    all
}
