//! Traduction d'un message (I-015) : le texte traduit d'abord, l'original à un clic et jamais perdu.

use std::collections::HashSet;

use ent_types::traduction::{libelles, mention, phrase_document, phrase_refus, TraductionDto};
use ent_web_api::MessageFil;
use ent_web_ui::{Bouton, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

/// Nombre de messages traduits d'office à l'ouverture d'un fil.
pub const AUTOMATIQUES: usize = 5;

/// Messages à traduire d'office : les derniers qui attendent encore, hors ceux déjà demandés.
/// `messages` est dans l'ordre d'affichage (du plus ancien au plus récent).
pub fn a_demander(messages: &[MessageFil], deja: &HashSet<Uuid>) -> Vec<Uuid> {
    messages
        .iter()
        .rev()
        .filter(|m| {
            m.traduction
                .as_ref()
                .is_some_and(|t| t.etat == "a_faire" && t.automatique)
        })
        .take(AUTOMATIQUES)
        .filter(|m| !deja.contains(&m.id))
        .map(|m| m.id)
        .collect()
}

/// Sens d'écriture de la langue.
pub fn sens(langue: &str) -> &'static str {
    if matches!(langue, "ar" | "fa" | "he" | "ur") {
        "rtl"
    } else {
        "ltr"
    }
}

/// Phrase d'un message non traduit, dans la langue du lecteur (le motif santé n'est jamais dit).
pub fn phrase_non_traduit(t: &TraductionDto) -> &'static str {
    match t.motif.as_deref() {
        Some("document") => phrase_document(&t.langue),
        _ if t.langue == "fr" => "Message non traduit automatiquement : à lire tel quel.",
        _ => phrase_refus(&t.langue),
    }
}

/// Corps d'un message avec sa traduction. `traduire` demande la traduction, `signaler` la dit fausse.
#[component]
pub fn CorpsTraduit(
    message_id: Uuid,
    corps: String,
    traduction: Option<TraductionDto>,
    #[prop(into)] en_demande: Signal<HashSet<Uuid>>,
    traduire: Callback<Uuid>,
    signaler: Callback<Uuid>,
) -> impl IntoView {
    let original = RwSignal::new(false);
    let Some(t) = traduction else {
        return view! { <p class="msg__corps">{corps}</p> }.into_any();
    };
    let l = libelles(&t.langue);
    let langue = t.langue.clone();
    let direction = sens(&langue);
    match (t.etat.as_str(), t.texte.clone()) {
        ("traduite", Some(texte)) => {
            let (voir_o, voir_t, signal) = (l.voir_original, l.voir_traduction, l.signaler);
            let note = mention(&t.langue);
            let langue_note = t.langue.clone();
            // Le personnel lit en français un message écrit dans une langue que l'on ne connaît pas toujours.
            let langue_originale = (t.langue != "fr").then_some("fr");
            view! {
                {move || if original.get() {
                    view! { <p class="msg__corps" lang=langue_originale dir="auto">{corps.clone()}</p> }.into_any()
                } else {
                    view! { <p class="msg__corps" lang=langue.clone() dir=direction>{texte.clone()}</p> }.into_any()
                }}
                <p class="msg__accuse" lang=langue_note dir=direction>{note}</p>
                <div class="msg__traduction">
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| original.update(|o| *o = !*o))>
                        {move || if original.get() { voir_t } else { voir_o }}
                    </Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| signaler.run(message_id))>
                        {signal}
                    </Bouton>
                </div>
            }
            .into_any()
        }
        ("refusee", _) => view! {
            <p class="msg__corps">{corps}</p>
            <p class="msg__accuse" lang=langue dir=direction>{phrase_non_traduit(&t)}</p>
        }
        .into_any(),
        (etat, _) => {
            let (bouton, attente) = (l.traduire, l.en_cours);
            let en_cours = etat == "en_cours";
            view! {
                <p class="msg__corps">{corps}</p>
                {move || if en_cours || en_demande.get().contains(&message_id) {
                    view! { <p class="msg__accuse" role="status">{attente}</p> }.into_any()
                } else {
                    view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| traduire.run(message_id))>
                            {bouton}
                        </Bouton>
                    }.into_any()
                }}
            }
            .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: u128, etat: &str, automatique: bool) -> MessageFil {
        MessageFil {
            id: Uuid::from_u128(id),
            fil_id: Uuid::nil(),
            auteur_user_id: Uuid::nil(),
            auteur_label: None,
            corps: "x".into(),
            created_at: String::new(),
            lu_par_moi: true,
            nb_accuses: 0,
            pieces: Vec::new(),
            traduction: Some(TraductionDto {
                langue: "ar".into(),
                etat: etat.into(),
                texte: None,
                motif: None,
                automatique,
            }),
        }
    }

    #[test]
    fn seuls_les_cinq_derniers_en_attente_partent_d_office() {
        let mut m: Vec<MessageFil> = (1..=8).map(|i| message(i, "a_faire", true)).collect();
        m.push(message(9, "traduite", true));
        let v = a_demander(&m, &HashSet::new());
        assert_eq!(v, [8u128, 7, 6, 5, 4].map(Uuid::from_u128).to_vec());
        let deja: HashSet<Uuid> = v.iter().copied().collect();
        assert!(
            a_demander(&m, &deja).is_empty(),
            "jamais deux fois, ni de plus anciens"
        );
        assert!(a_demander(
            &[message(1, "a_faire", false), message(2, "echec", true)],
            &HashSet::new()
        )
        .is_empty());
    }

    #[test]
    fn sens_et_phrases() {
        assert_eq!((sens("ar"), sens("tr")), ("rtl", "ltr"));
        let mut t = message(1, "refusee", true).traduction.unwrap();
        t.motif = Some("document".into());
        assert_eq!(phrase_non_traduit(&t), phrase_document("ar"));
        t.motif = Some("non_traduit".into());
        assert_eq!(phrase_non_traduit(&t), phrase_refus("ar"));
    }
}
