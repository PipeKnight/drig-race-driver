//! The cars in the garage behind the menus: the player's team car on the
//! grid's first slot and the team-mate's on the second, where the garage has
//! one (docs/GARAGE_WORLD.md).
use super::*;
use grid_formats::car_decals::Number;
use grid_tools::career::{Career, data::Catalogue};

/// The model index of the team-mate's car; the player's is 0.
const MATE: usize = 1;

/// The team as the garage shows it.
#[derive(Clone, Debug)]
pub(crate) struct Team {
    pub(crate) car: CarModel,
    design: team_livery::Design,
    /// The player's number and the team-mate's.
    numbers: [Number; 2],
}

impl Team {
    /// What both cars wear in a team livery.
    pub(crate) fn wear(
        choices: &grid_tools::career::LiveryChoices,
        livery: grid_tools::career::TeamLivery,
    ) -> Result<crate::garage_repaint::Wear, Box<dyn std::error::Error>> {
        let design = team_livery::Design::from_choice(choices, livery).ok_or("the team livery is not in the database")?;
        Ok((design, numbers(&choices.numbers, livery.number)?))
    }

    /// Lets the parked cars be painted anew. Call it after the last step of
    /// their pictures.
    pub(crate) fn repaintable(&self, app: &mut App, root: &Path, car: &Car, shading: Option<&mut car_baked_shading::SunTint>) {
        let keys = [0, MATE].map(|m| body_key(&self.car, m)).to_vec();
        let shading = shading.map(car_baked_shading::SunTint::take_bodies).unwrap_or_default();
        crate::garage_repaint::install(app, root, &self.car, (self.design.clone(), self.numbers), keys, car, shading);
    }

    /// The newest car of `career` in the team's livery. Before the player has
    /// a team: the career's first car (`career_global_settings`) in the livery
    /// of a new profile.
    pub(crate) fn load(catalogue: &Catalogue, career: Option<&Career>) -> Result<Self, Box<dyn std::error::Error>> {
        let owned = career.and_then(|career| career.cars.last()).map(|car| car.vehicle_id);
        let vehicle = owned
            .and_then(|id| catalogue.vehicles.get(&id))
            .or_else(|| catalogue.vehicles.get(&catalogue.initial_vehicle_id))
            .ok_or("the career's first car is not in the database")?;
        let livery = career
            .and_then(|career| career.team_livery)
            .or_else(|| catalogue.start_livery())
            .ok_or("no livery for the team")?;
        let (design, numbers) = Self::wear(&catalogue.livery_choices, livery)?;
        Ok(Self { car: CarModel::new(&vehicle.stem)?, design, numbers })
    }

    /// Paints the player's car, already in `car`, in the team's livery.
    pub(crate) fn paint_player(&self, root: &Path, car: &mut Car) -> Result<(), Box<dyn std::error::Error>> {
        paint(root, &self.car, car, 0, &(self.design.clone(), self.numbers))
    }

    /// Parks the team-mate's car on the garage's second slot, if it has one.
    /// Only the model is registered: `car_model` lists the cars that race.
    pub(crate) fn park_mate(
        &self,
        root: &Path,
        route: &Route,
        lod: &str,
        car: &mut Car,
        field: &mut Field,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        if grid_slot(root, route, "slot_01").is_err() {
            return Ok(false);
        }
        let slot = parked(root, route, &self.car, "slot_01")?;
        append_car(root, lod, car, slot, &self.car, MATE, None)?;
        field.models.push(self.car.clone());
        paint(root, &self.car, car, MATE, &(self.design.clone(), self.numbers))?;
        Ok(true)
    }
}

/// The key of the body picture of the car `model` at the index `m`.
pub(crate) fn body_key(model: &CarModel, m: usize) -> String {
    format!("{}{}", model_prefix(m), model.texture("main"))
}

/// Paints the car `model`, already in `car` at the index `m`.
pub(crate) fn paint(
    root: &Path,
    model: &CarModel,
    car: &mut Car,
    m: usize,
    (design, numbers): &crate::garage_repaint::Wear,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut textures = team_livery::load(root, model, &model_prefix(m), design)?;
    let body = textures.get_mut(&body_key(model, m)).ok_or("the team livery has no body")?;
    *body = car_numbers::prepared(root, model, body, numbers[m])?;
    car.textures.extend(textures);
    Ok(())
}

/// Where a car stands on a slot: 0x915270's mode 2, the middle of its hull on
/// the middle of the slot's rectangle (docs/START_FORMATION.md section 2). A
/// race's cars line up by their fronts. Its wheels stand on the floor as on a
/// race's grid: in the first garage the marker lies 7 cm lower than that.
pub(crate) fn parked(root: &Path, route: &Route, car: &CarModel, slot: &str) -> Result<Mat4, Box<dyn std::error::Error>> {
    let mut place = match grid_tools::source_vehicle::Runtime::load(root, route, car, slot, 0) {
        Ok(runtime) => Mat4::from_cols_array(&runtime.pose()) * model_offset(&runtime),
        Err(error) => {
            eprintln!("garage_car slot={slot} stands at the marker's height: {error}");
            grid_slot(root, route, slot)?
        }
    };
    let hull = grid_formats::car_collision::read(&grid_formats::binxml::read(&read(&root.join(car.file(".ned")))?)?)?;
    let grids = read(&root.join(route.file("grids.pssg")))?;
    let marker = grid_formats::grid::read_slot(&pssg::read_tree(&grids)?, slot.as_bytes(), route.subroute())?;
    let middle = place.transform_vector3(Vec3::Z * (hull.bounds.max[2] + hull.bounds.min[2]) / 2.);
    let [x, _, z] = marker.center;
    (place.w_axis.x, place.w_axis.z) = (x - middle.x, z - middle.z);
    println!("garage_car slot={slot} hull={:?} at={:?}", [hull.bounds.min[2], hull.bounds.max[2]], place.w_axis.truncate().to_array());
    Ok(place)
}

/// The team's number and the next one of the table: the original's garages
/// show 07 and 08 on a new profile.
fn numbers(table: &[(i32, String)], id: i32) -> Result<[Number; 2], Box<dyn std::error::Error>> {
    let at = table.iter().position(|n| n.0 == id).ok_or("the team's number is not in the database")?;
    let number = |i: usize| Number::parse(&table[i % table.len()].1).map_err(Box::<dyn std::error::Error>::from);
    Ok([number(at)?, number(at + 1)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_parked_car_stands_in_the_middle_of_its_slot() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let car = CarModel::new("bos").unwrap();
        // The hubs of the original's car in the first garage stand 0.445 m high,
        // 0.06 m more than on the marker [M]; the lifts' markers are right.
        for (phase, slot, middle, raised) in
            [(1, "slot_00", 0.37265, 0.07), (3, "slot_01", 2.12411, 0.), (4, "slot_01", 2.03815, 0.)]
        {
            let (route, _) = garage_world::prepare_preview(&root, phase).unwrap();
            let ned = read(&root.join(car.file(".ned"))).unwrap();
            let hull = grid_formats::car_collision::read(&grid_formats::binxml::read(&ned).unwrap()).unwrap();
            let start = std::time::Instant::now();
            let place = parked(&root, &route, &car, slot).unwrap();
            println!("{phase} {slot} placed in {:?}", start.elapsed());
            let [rear, front] = [hull.bounds.min[2], hull.bounds.max[2]].map(|z| place.transform_point3(Vec3::Z * z));
            assert!(((rear.x + front.x) / 2. - middle).abs() < 1e-3, "{phase} {slot} {rear:?} {front:?}");
            let marker = grid_slot(&root, &route, slot).unwrap().w_axis.y;
            assert!((place.w_axis.y - marker - raised).abs() < 0.01, "{phase} {slot} {} {marker}", place.w_axis.y);
        }
    }

    #[test]
    fn the_team_mate_takes_the_next_number() {
        let table = vec![(11, "00".to_owned()), (18, "07".to_owned()), (19, "08".to_owned())];
        let parse = |text| Number::parse(text).unwrap();
        assert_eq!(numbers(&table, 18).unwrap(), [parse("07"), parse("08")]);
        assert_eq!(numbers(&table, 19).unwrap(), [parse("08"), parse("00")], "the last wraps to the first");
        assert!(numbers(&table, 5).is_err());
    }

    #[test]
    #[ignore = "requires GRID_GAME_ROOT pointing to purchased resources"]
    fn a_new_profile_shows_the_first_car_in_the_default_livery() {
        let root = std::path::PathBuf::from(std::env::var_os("GRID_GAME_ROOT").unwrap());
        let team = Team::load(&Catalogue::load(&root).unwrap(), None).unwrap();
        assert_eq!(team.car.stem(), "bos");
        assert_eq!(team.design.write(), "blank.pssg,d99126,2a2a2a,fcfcfc,07");
        assert_eq!(team.numbers, [Number::parse("07").unwrap(), Number::parse("08").unwrap()]);
    }
}
