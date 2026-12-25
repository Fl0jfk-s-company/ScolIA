//! Options du car : reste sur place et consignes au transporteur (reprises dans la demande de devis).

use ent_types::voyages::SortieSaisieDto;
use ent_web_ui::{Case, ZoneTexte};
use leptos::prelude::*;

#[component]
pub fn OptionsCar(
    prefixe: &'static str,
    car: RwSignal<bool>,
    sur_place: RwSignal<bool>,
    consignes: RwSignal<String>,
) -> impl IntoView {
    view! {
        {move || car.get().then(|| view! {
            <Case id=format!("{prefixe}-sur-place") libelle="Le car reste sur place" coche=sur_place/>
            <ZoneTexte id=format!("{prefixe}-consignes") libelle="Consignes au transporteur" valeur=consignes/>
        })}
    }
}

/// Reporte les options dans le corps envoyé ; sans car, rien n'est changé.
pub fn appliquer(dto: &mut SortieSaisieDto, sur_place: bool, consignes: &str) {
    if dto.besoin_car {
        dto.car_sur_place = sur_place;
        dto.consignes_transport =
            (!consignes.trim().is_empty()).then(|| consignes.trim().to_string());
    }
}
