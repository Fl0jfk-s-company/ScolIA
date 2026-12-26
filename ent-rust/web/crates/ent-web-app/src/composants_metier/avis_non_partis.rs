//! « Des avis d'absence ne sont pas partis » (socle 28, MS9, R-MSE7) : en tête des écrans qui suivent les absences, les
//! familles à appeler. Rien ne s'affiche si tout est parti, ou si le serveur ne donne pas cette liste à la personne.

use ent_types::etat_service::AvisNonPartis;
use ent_web_ui::{Alerte, Niveau};
use leptos::prelude::*;

use crate::noyau::session;
use crate::noyau::temps::a_paris;

/// Titre du bandeau, et la consigne qui va avec. Vide : rien à montrer.
pub fn phrase(a: &AvisNonPartis) -> Option<(String, &'static str)> {
    let titre = match a.total {
        t if t <= 0 => return None,
        1 => "Un avis d'absence n'est pas parti aujourd'hui.".to_string(),
        n => format!("{n} avis d'absence ne sont pas partis aujourd'hui."),
    };
    let consigne = if a.total > 1 && a.total == a.avis_du_jour {
        "Aucun avis n'est parti : l'envoi est sans doute en panne. Appelez ces familles."
    } else {
        "La famille n'est pas prévenue. Appelez-la."
    };
    Some((titre, consigne))
}

#[component]
pub fn ListeAvisNonPartis(avis: AvisNonPartis) -> impl IntoView {
    phrase(&avis).map(|(titre, consigne)| {
        view! {
            <Alerte niveau=Niveau::Erreur titre=titre>
                <p>{consigne}</p>
                <ul>
                    {avis
                        .eleves
                        .into_iter()
                        .map(|e| {
                            let classe = e.classe.map(|c| format!(", {c}")).unwrap_or_default();
                            let detail = format!("{classe} (avis de {})", a_paris(e.le).format("%H:%M"));
                            view! {
                                <li>
                                    <a href=format!("/web/eleves/{}", e.eleve_id)>{e.eleve}</a>
                                    {detail}
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </Alerte>
        }
    })
}

/// La même liste, chargée par l'écran où elle est posée. Un échec se tait : c'est un rappel, pas l'écran.
#[component]
pub fn RappelAvisNonPartis() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().etat_service().await });
    move || {
        etat.get()
            .and_then(Result::ok)
            .and_then(|e| e.avis)
            .map(|a| view! { <ListeAvisNonPartis avis=a/> })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_panne_d_envoi_se_dit() {
        let a = |total, avis_du_jour| AvisNonPartis {
            total,
            avis_du_jour,
            eleves: Vec::new(),
        };
        assert!(phrase(&a(0, 12)).is_none());
        assert!(
            phrase(&a(1, 1)).is_some_and(|(t, c)| t.starts_with("Un avis") && !c.contains("panne"))
        );
        assert!(
            phrase(&a(3, 12)).is_some_and(|(t, c)| t.starts_with("3 avis") && !c.contains("panne"))
        );
        assert!(phrase(&a(12, 12)).is_some_and(|(_, c)| c.contains("panne")));
    }
}
