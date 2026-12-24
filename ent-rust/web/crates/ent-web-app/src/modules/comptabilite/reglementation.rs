//! Réglementation comptable (socle 48, lot CG19) : paramètres datés (seuils, taux, références de texte, formats) et notes de version.
//! L'écran n'ajoute aucune règle : droits `comptabilite.*`, ajout seul, date postérieure à la dernière valeur et genre de la valeur
//! sont ceux du serveur. Une valeur passée ne se réécrit pas : on en fixe une nouvelle à une date postérieure.

use chrono::NaiveDate;
use ent_types::comptabilite_reglementaire::{
    FixerParametreBody, NoteVersionDto, ParametreDto, PublierNoteBody, VersionParametreDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// `4000` → `40 %`, `550` → `5,5 %`, `210` → `2,1 %`.
pub fn taux(bp: i32) -> String {
    if bp % 100 == 0 {
        format!("{} %", bp / 100)
    } else if bp % 10 == 0 {
        format!("{},{} %", bp / 100, (bp % 100) / 10)
    } else {
        format!("{},{:02} %", bp / 100, bp % 100)
    }
}

pub fn valeur_lisible(centimes: Option<i64>, bp: Option<i32>, texte: Option<&str>) -> String {
    if let Some(c) = centimes {
        euros(c)
    } else if let Some(b) = bp {
        taux(b)
    } else {
        texte.unwrap_or("—").to_string()
    }
}

/// « Seuil … : 60 000,00 € depuis le 01/04/2026 (décret…) ; prochain changement le 01/01/2027 ».
pub fn phrase_parametre(p: &ParametreDto) -> String {
    let mut s = format!(
        "{} : {} depuis le {} ({})",
        p.libelle,
        valeur_lisible(p.valeur_centimes, p.valeur_bp, p.valeur_texte.as_deref()),
        p.valide_du.format("%d/%m/%Y"),
        p.source
    );
    if let Some(d) = p.prochain_changement {
        s.push_str(&format!(
            " ; prochain changement le {}",
            d.format("%d/%m/%Y")
        ));
    }
    s
}

pub fn phrase_version(v: &VersionParametreDto) -> String {
    let fin = v
        .valide_au
        .map(|d| format!("au {}", d.format("%d/%m/%Y")))
        .unwrap_or_else(|| "sans fin connue".into());
    format!(
        "Du {} {} : {} ({})",
        v.valide_du.format("%d/%m/%Y"),
        fin,
        valeur_lisible(v.valeur_centimes, v.valeur_bp, v.valeur_texte.as_deref()),
        v.source
    )
}

/// Compose la nouvelle valeur selon le genre du paramètre (`montant_centimes`, `taux_bp`, `texte`).
pub fn composer_fixer(
    parametre: Option<&ParametreDto>,
    date: &str,
    valeur: &str,
    source: &str,
) -> Result<FixerParametreBody, String> {
    let p = parametre.ok_or_else(|| "Choisissez un paramètre.".to_string())?;
    let valide_du = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date d'effet obligatoire.".to_string())?;
    let source = source.trim();
    if !(3..=300).contains(&source.chars().count()) {
        return Err(
            "Source obligatoire : le texte officiel ou la décision (3 à 300 caractères).".into(),
        );
    }
    let mut b = FixerParametreBody {
        cle: p.cle.clone(),
        valide_du,
        valeur_centimes: None,
        valeur_bp: None,
        valeur_texte: None,
        source: source.to_string(),
    };
    match p.genre.as_str() {
        "montant_centimes" => b.valeur_centimes = Some(centimes_depuis_saisie(valeur)?),
        "taux_bp" => {
            // « 20 » ou « 5,5 » (pourcents) → points de base.
            let c = centimes_depuis_saisie(valeur)?;
            if c > 10_000 {
                return Err("Taux : entre 0 et 100 %.".into());
            }
            b.valeur_bp = Some(c as i32);
        }
        _ => {
            let t = valeur.trim();
            if t.is_empty() || t.chars().count() > 300 {
                return Err("Valeur : 1 à 300 caractères.".into());
            }
            b.valeur_texte = Some(t.to_string());
        }
    }
    Ok(b)
}

pub fn composer_note(
    titre: &str,
    contenu: &str,
    date: &str,
    cle: &str,
) -> Result<PublierNoteBody, String> {
    let (t, c) = (titre.trim(), contenu.trim());
    if !(3..=120).contains(&t.chars().count()) {
        return Err("Titre : 3 à 120 caractères.".into());
    }
    if !(1..=2000).contains(&c.chars().count()) {
        return Err("Contenu : 1 à 2 000 caractères.".into());
    }
    let date_effet = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date d'effet obligatoire.".to_string())?;
    Ok(PublierNoteBody {
        titre: t.to_string(),
        contenu: c.to_string(),
        date_effet,
        cle: (!cle.is_empty()).then(|| cle.to_string()),
    })
}

pub fn phrase_note(n: &NoteVersionDto) -> String {
    format!(
        "{} — effet le {} : {}",
        n.titre,
        n.date_effet.format("%d/%m/%Y"),
        n.contenu
    )
}

#[component]
pub fn Reglementation(rev: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let date = RwSignal::new(String::new());
    let choisi = RwSignal::new(String::new());
    let date_effet = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let contenu = RwSignal::new(String::new());
    let note_date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let parametres = LocalResource::new(move || {
        let (d, _) = (date.get(), rev.get());
        async move { session::client().cg_parametres(Some(d.as_str())).await }
    });
    let historique = LocalResource::new(move || {
        let (c, _) = (choisi.get(), rev.get());
        async move {
            if c.is_empty() {
                Ok(Vec::new())
            } else {
                session::client().cg_parametre_historique(&c).await
            }
        }
    });
    let notes = LocalResource::new(move || {
        let _ = rev.get();
        async move { session::client().cg_notes_version().await }
    });
    view! {
        <section aria-labelledby="cg-reglementation">
            <h2 id="cg-reglementation" class="vs-section-titre">"Veille réglementaire"</h2>
            <p class="texte-attenue">"Seuils, taux, références de texte et formats sont des valeurs datées avec leur source : rien n'est codé en dur. Une valeur passée ne se réécrit pas, on fixe la suivante à une date postérieure."</p>
            {move || moteur.get().a("comptabilite.lire").then(|| view! {
                <ChampTexte id="cg-reg-date" libelle="Valeurs en vigueur le (vide : aujourd'hui)" valeur=date genre="date"/>
                {move || match parametres.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des paramètres…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parametres.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun paramètre : initialisez le catalogue."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let options: Vec<(String, String)> = l.iter().map(|p| (p.cle.clone(), p.libelle.clone())).collect();
                        let pour_fixer = l.clone();
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {l.iter().map(|p| view! { <li class="voy-ligne">{phrase_parametre(p)}</li> }).collect_view()}
                            </ul>
                            <Selection id="cg-reg-choix" libelle="Paramètre (historique et nouvelle valeur)" valeur=choisi options=options/>
                            {move || match historique.get() {
                                Some(Ok(h)) if !h.is_empty() => view! {
                                    <ul class="voy-liste voy-liste--simple">
                                        {h.iter().map(|v| view! { <li class="voy-ligne">{phrase_version(v)}</li> }).collect_view()}
                                    </ul>
                                }.into_any(),
                                _ => ().into_any(),
                            }}
                            {move || moteur.get().a("comptabilite.parametrer").then({
                                let pour_fixer = pour_fixer.clone();
                                move || view! {
                                    <ChampTexte id="cg-reg-effet" libelle="Date d'effet de la nouvelle valeur" valeur=date_effet genre="date"/>
                                    <ChampTexte id="cg-reg-valeur" libelle="Nouvelle valeur (euros, pourcentage ou texte selon le paramètre)" valeur=valeur/>
                                    <ChampTexte id="cg-reg-source" libelle="Source (texte officiel ou décision)" valeur=source/>
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let c = choisi.get_untracked();
                                        let p = pour_fixer.iter().find(|p| p.cle == c);
                                        match composer_fixer(p, &date_effet.get_untracked(), &valeur.get_untracked(), &source.get_untracked()) {
                                            Err(m) => erreur.set(Some(m)),
                                            Ok(b) => {
                                                erreur.set(None);
                                                ecriture.lancer(async move {
                                                    session::client().cg_parametre_fixer(&b).await?;
                                                    Ok("Valeur datée enregistrée.".to_string())
                                                })
                                            }
                                        }
                                    })>"Fixer cette valeur"</Bouton>
                                }
                            })}
                        }.into_any()
                    }
                }}
                {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let r = session::client().cg_reglementation_initialiser().await?;
                            Ok(format!("{} valeur(s) de départ ajoutée(s).", r.ajoutes))
                        })
                    })>"Initialiser le catalogue"</Bouton>
                })}
                <h3>"Notes de version réglementaire"</h3>
                {move || match notes.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des notes…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| notes.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune note publiée."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.iter().map(|n| view! { <li class="voy-ligne">{phrase_note(n)}</li> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
                {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                    <ChampTexte id="cg-reg-titre" libelle="Titre de la note" valeur=titre/>
                    <ZoneTexte id="cg-reg-contenu" libelle="Contenu" valeur=contenu/>
                    <ChampTexte id="cg-reg-note-date" libelle="Date d'effet" valeur=note_date genre="date"/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_note(&titre.get_untracked(), &contenu.get_untracked(), &note_date.get_untracked(), &choisi.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().cg_publier_note(&b).await?;
                                    Ok("Note publiée.".to_string())
                                })
                            }
                        }
                    })>"Publier la note"</Bouton>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(genre: &str) -> ParametreDto {
        ParametreDto {
            cle: "k".into(),
            libelle: "Seuil".into(),
            genre: genre.into(),
            valeur_centimes: Some(6_000_000),
            valeur_bp: None,
            valeur_texte: None,
            valide_du: NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
            source: "décret".into(),
            prochain_changement: NaiveDate::from_ymd_opt(2027, 1, 1),
        }
    }

    #[test]
    fn taux_lisibles() {
        assert_eq!(taux(2000), "20 %");
        assert_eq!(taux(550), "5,5 %");
        assert_eq!(taux(210), "2,1 %");
        assert_eq!(taux(205), "2,05 %");
    }

    #[test]
    fn phrase_d_un_parametre() {
        let p = phrase_parametre(&param("montant_centimes"));
        assert!(
            p.contains("60\u{202f}000,00\u{a0}€")
                && p.contains("depuis le 01/04/2026")
                && p.contains("prochain changement le 01/01/2027"),
            "{p}"
        );
    }

    #[test]
    fn composition_selon_le_genre() {
        let b = composer_fixer(
            Some(&param("montant_centimes")),
            "2027-01-01",
            "70 000",
            " décret ",
        )
        .unwrap();
        assert_eq!(
            (b.valeur_centimes, b.source.as_str()),
            (Some(7_000_000), "décret")
        );
        let b = composer_fixer(Some(&param("taux_bp")), "2030-01-01", "5,5", "loi").unwrap();
        assert_eq!(b.valeur_bp, Some(550));
        let b = composer_fixer(Some(&param("texte")), "2030-01-01", " CIBS ", "loi").unwrap();
        assert_eq!(b.valeur_texte.as_deref(), Some("CIBS"));
        assert!(composer_fixer(None, "2030-01-01", "1", "loi").is_err());
        assert!(composer_fixer(Some(&param("texte")), "", "x", "loi").is_err());
        assert!(composer_fixer(Some(&param("texte")), "2030-01-01", "x", " ").is_err());
        assert!(composer_fixer(Some(&param("taux_bp")), "2030-01-01", "150", "loi").is_err());
        assert!(
            composer_fixer(Some(&param("montant_centimes")), "2030-01-01", "abc", "loi").is_err()
        );
    }

    #[test]
    fn composition_d_une_note() {
        let n = composer_note(" Seuil relevé ", "60 000 € HT", "2026-04-01", "").unwrap();
        assert_eq!((n.titre.as_str(), n.cle), ("Seuil relevé", None));
        assert!(composer_note("x", "c", "2026-04-01", "").is_err());
        assert!(composer_note("Titre", "", "2026-04-01", "").is_err());
        assert!(composer_note("Titre", "c", "n'importe quoi", "").is_err());
        assert_eq!(
            composer_note("Titre", "c", "2026-04-01", "k")
                .unwrap()
                .cle
                .as_deref(),
            Some("k")
        );
    }
}
