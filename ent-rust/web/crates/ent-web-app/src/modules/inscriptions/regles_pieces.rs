//! Pièces demandées par campagne, avec leur condition (socle 3, lot I3). La liste entière est
//! envoyée à chaque enregistrement : les règles non touchées sont renvoyées telles quelles.

use ent_web_api::types_inscriptions_pieces::{ConditionPieceDto, ReglePieceDto, ReglesPiecesBody};
use ent_web_ui::{
    use_notifications, Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Taille,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const MOMENTS: [(&str, &str); 4] = [
    ("depot", "au dépôt du dossier"),
    ("admission", "après l'admission"),
    ("confirmation", "à la confirmation"),
    ("rentree", "avant la rentrée"),
];

const CONDITIONS: [(&str, &str); 7] = [
    ("", "Toujours demandée"),
    ("foyers_distincts", "Parents dans deux foyers"),
    ("autorite_exclusive", "Autorité parentale exclusive"),
    ("responsable_tuteur", "Responsable tuteur"),
    (
        "autre_etablissement",
        "Élève venant d'un autre établissement",
    ),
    ("niveau", "Pour un niveau (code à préciser)"),
    ("regime", "Pour un régime (externe, demi_pension, interne)"),
];

fn libelle_condition(c: &ConditionPieceDto) -> String {
    let nom = CONDITIONS
        .iter()
        .find(|(k, _)| *k == c.cle)
        .map_or(c.cle.as_str(), |(_, l)| l);
    match c.valeur.as_str() {
        "true" => nom.to_string(),
        "false" => format!("sauf : {nom}"),
        v => format!("{nom} : {v}"),
    }
}

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Code d'une pièce libre : minuscules, chiffres et soulignés, tiré du libellé.
fn code_de(libelle: &str) -> String {
    let mut code = String::new();
    for c in libelle.trim().to_lowercase().chars() {
        let c = match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'ù' | 'û' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            code.push(c);
        } else if !code.is_empty() && !code.ends_with('_') {
            code.push('_');
        }
    }
    code.truncate(40);
    code.trim_end_matches('_').to_string()
}

#[component]
pub fn ReglesPieces(campagne_id: Uuid) -> impl IntoView {
    let regles = LocalResource::new(move || async move {
        session::client()
            .inscription_regles_pieces(campagne_id)
            .await
    });
    let notifications = use_notifications();
    let erreur = RwSignal::new(None::<String>);
    let enregistrer = Callback::new(move |liste: Vec<ReglePieceDto>| {
        spawn_local(async move {
            match session::client()
                .inscription_definir_regles_pieces(campagne_id, &ReglesPiecesBody { regles: liste })
                .await
            {
                Ok(_) => {
                    erreur.set(None);
                    notifications.succes("Pièces demandées enregistrées.");
                    regles.refetch();
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let libelle = RwSignal::new(String::new());
    let moment = RwSignal::new("depot".to_string());
    let cle = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let bloquante = RwSignal::new(true);
    view! {
        <section class="pile" aria-labelledby="ins-regles">
            <h3 id="ins-regles">"Pièces demandées"</h3>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match regles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des pièces…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/> }.into_any(),
                Some(Ok(liste)) => {
                    let toutes = StoredValue::new(liste.clone());
                    view! {
                        <ul class="pile">
                            {liste.into_iter().enumerate().map(|(i, r)| {
                                let conditions = r.conditions.iter().map(libelle_condition).collect::<Vec<_>>().join(", ");
                                view! {
                                    <li>
                                        <strong>{r.libelle.clone()}</strong>
                                        {if r.bloquante { " (bloquante)" } else { "" }}
                                        {format!(" · {}", MOMENTS.iter().find(|(k, _)| *k == r.moment).map_or(r.moment.as_str(), |(_, l)| l))}
                                        {(!conditions.is_empty()).then(|| format!(" · {conditions}"))}
                                        " "
                                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                            libelle_accessible=format!("Retirer {}", r.libelle)
                                            on_click=Callback::new(move |_| {
                                                let mut l = toutes.get_value();
                                                l.remove(i);
                                                enregistrer.run(l);
                                            })>"Retirer"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <ChampTexte id="ins-regle-libelle" libelle="Nouvelle pièce" valeur=libelle/>
                        <Selection id="ins-regle-moment" libelle="Demandée" valeur=moment
                            options={paires(&MOMENTS)}/>
                        <Selection id="ins-regle-condition" libelle="Condition" valeur=cle
                            options={paires(&CONDITIONS)}/>
                        <Show when=move || matches!(cle.get().as_str(), "niveau" | "regime")>
                            <ChampTexte id="ins-regle-valeur" libelle="Niveau ou régime" valeur=valeur/>
                        </Show>
                        <Case id="ins-regle-bloquante" libelle="La validation attend cette pièce" coche=bloquante/>
                        <p><Bouton on_click=Callback::new(move |_| {
                            let nom = libelle.get_untracked().trim().to_string();
                            let code = code_de(&nom);
                            if code.is_empty() {
                                return erreur.set(Some("Donnez un nom à la pièce.".into()));
                            }
                            let k = cle.get_untracked();
                            let conditions = if k.is_empty() {
                                Vec::new()
                            } else {
                                let v = if matches!(k.as_str(), "niveau" | "regime") {
                                    valeur.get_untracked().trim().to_string()
                                } else {
                                    "true".to_string()
                                };
                                vec![ConditionPieceDto { cle: k, valeur: v }]
                            };
                            let mut l = toutes.get_value();
                            l.push(ReglePieceDto {
                                code_type: code,
                                libelle: nom,
                                consigne: None,
                                moment: moment.get_untracked(),
                                bloquante: bloquante.get_untracked(),
                                portee: "dossier".into(),
                                conditions,
                            });
                            libelle.set(String::new());
                            enregistrer.run(l);
                        })>"Ajouter la pièce"</Bouton></p>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_et_condition_lisibles() {
        assert_eq!(
            code_de(" Attestation d'assurance "),
            "attestation_d_assurance"
        );
        assert_eq!(code_de("é"), "e");
        assert_eq!(code_de("??"), "");
        let c = ConditionPieceDto {
            cle: "niveau".into(),
            valeur: "6E".into(),
        };
        assert!(libelle_condition(&c).ends_with(": 6E"));
    }
}
