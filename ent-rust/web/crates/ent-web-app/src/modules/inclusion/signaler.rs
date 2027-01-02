//! `/web/inclusion/signaler` (INC-110) : un professeur, la vie scolaire, un accompagnant ou le référent signale ce qu'il
//! observe. Le texte est scellé ; seul le référent le lit. Le serveur juge qui peut signaler quel élève et refuse un
//! texte qui nomme un diagnostic.

use ent_web_ui::{AccesRefuse, Bouton, EnTetePage, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Longueur maximale admise par le serveur.
const TEXTE_MAX: usize = 300;

/// Refus évidents avant l'envoi ; le serveur reste juge.
fn controle(eleve: Option<Uuid>, texte: &str) -> Result<(Uuid, String), &'static str> {
    let eleve = eleve.ok_or("Choisissez l'élève.")?;
    let t = texte.trim();
    if t.is_empty() {
        return Err("Décrivez ce que vous observez.");
    }
    if t.chars().count() > TEXTE_MAX {
        return Err("300 caractères au plus.");
    }
    Ok((eleve, t.to_string()))
}

#[component]
pub fn PageSignalerBesoin() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! {
                <AccesRefuse message="Le signalement d'un besoin est réservé au personnel. Parlez-en au professeur principal."/>
            }.into_any(),
            _ => view! { <FormulaireSignalement/> }.into_any(),
        }}
    }
}

#[component]
fn FormulaireSignalement() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let texte = RwSignal::new(String::new());
    let accompagne = RwSignal::new(String::new());
    // Un accompagnant n'a pas forcément l'annuaire : ses élèves lui sont proposés directement.
    let accompagnes = LocalResource::new(|| async {
        session::client()
            .inclusion_mes_accompagnes()
            .await
            .unwrap_or_default()
    });
    Effect::new(move |_| {
        let id = accompagne.get();
        if let Some(a) = accompagnes
            .get()
            .and_then(|l| l.into_iter().find(|a| a.eleve_id.to_string() == id))
        {
            choisi.set(Some((a.eleve_id, format!("{} {}", a.prenom, a.nom))));
        }
    });
    let envoyer =
        move |_| match controle(choisi.get_untracked().map(|c| c.0), &texte.get_untracked()) {
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
            Ok((eleve, t)) => ecriture.lancer(async move {
                session::client()
                    .inclusion_besoin_signaler(eleve, &t)
                    .await?;
                texte.set(String::new());
                choisi.set(None);
                accompagne.set(String::new());
                Ok("Besoin signalé. Le référent de l'inclusion le traitera.".to_string())
            }),
        };
    view! {
        <Title text="Signaler un besoin"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Signaler un besoin".to_string()
            sous_titre="Ce que vous observez en classe, sans nommer de trouble ni de diagnostic. Seul le référent de l'inclusion le lit.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || accompagnes.get().filter(|l| !l.is_empty()).map(|l| {
            let mut options = vec![(String::new(), "Choisir…".to_string())];
            options.extend(l.iter().map(|a| (a.eleve_id.to_string(), format!("{} {}", a.prenom, a.nom))));
            view! { <Selection id="sig-acc" libelle="Un élève que j'accompagne" valeur=accompagne options=options/> }
        })}
        <RechercheEleve id="sig-eleve" libelle="Élève (nom ou prénom)" on_choisir=Callback::new(move |c| choisi.set(Some(c)))/>
        {move || choisi.get().map(|(_, n)| view! { <p role="status"><strong>"Élève choisi : "{n}</strong></p> })}
        <ZoneTexte id="sig-texte" libelle="Difficulté observée (300 caractères au plus)" valeur=texte/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Signaler au référent"</Bouton>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sans_eleve_ou_sans_texte_rien_ne_part() {
        let e = Uuid::from_u128(1);
        assert!(controle(None, "x").is_err());
        assert!(controle(Some(e), "  ").is_err());
        assert!(controle(Some(e), &"a".repeat(301)).is_err());
        assert_eq!(controle(Some(e), " Perd le fil ").unwrap().1, "Perd le fil");
    }
}
