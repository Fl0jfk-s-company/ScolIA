//! Convention avec le partenaire et code de suivi (socle 43, PS9), dans la fiche d'une offre.

use ent_types::periscolaire_services::{ConventionBody, ConventionDto};
use ent_web_ui::{Badge, Bouton, ChampTexte, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_etat(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "a_jour" => ("Convention à jour", TonEtat::Ok),
        "expire_bientot" => ("Expire dans moins de 60 jours", TonEtat::Info),
        "a_signer" => ("À signer", TonEtat::Info),
        "assurance_expiree" => ("Assurance expirée", TonEtat::Mal),
        "expiree" => ("Convention expirée", TonEtat::Mal),
        _ => ("Sans convention", TonEtat::Neutre),
    }
}

fn date_saisie(s: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

#[component]
pub fn ConventionOffre(offre: Uuid) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().partenariats_conventions().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="per-section" aria-labelledby="part-convention">
            <h2 id="part-convention">"Convention et suivi du partenaire"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la convention…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => match l.into_iter().find(|c| c.offre_id == offre) {
                    Some(c) => view! { <Fiche c=c ecriture=ecriture/> }.into_any(),
                    None => view! { <p class="texte-attenue">"Offre archivée."</p> }.into_any(),
                },
            }}
        </section>
    }
}

#[component]
fn Fiche(c: ConventionDto, ecriture: Ecriture) -> impl IntoView {
    let offre = c.offre_id;
    let (libelle, ton) = libelle_etat(&c.etat);
    let texte =
        |d: Option<chrono::NaiveDate>| RwSignal::new(d.map(|d| d.to_string()).unwrap_or_default());
    let reference = RwSignal::new(c.reference);
    let signataire = RwSignal::new(c.signataire);
    let (du, au, signee, assurance) = (
        texte(c.du),
        texte(c.au),
        texte(c.signee_le),
        texte(c.assurance_au),
    );
    let code = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(d), Some(a)) = (
            date_saisie(&du.get_untracked()),
            date_saisie(&au.get_untracked()),
        ) else {
            erreur.set(Some(
                "Les dates de début et de fin sont obligatoires.".into(),
            ));
            return;
        };
        erreur.set(None);
        let b = ConventionBody {
            reference: reference.get_untracked(),
            signataire: signataire.get_untracked(),
            du: d,
            au: a,
            signee_le: date_saisie(&signee.get_untracked()),
            assurance_au: date_saisie(&assurance.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .partenariat_enregistrer_convention(offre, &b)
                .await?;
            Ok("Convention enregistrée.".to_string())
        });
    };
    view! {
        <p><Badge libelle=libelle.to_string() ton=ton/></p>
        <form class="per-formulaire" on:submit=envoyer novalidate>
            <ChampTexte id="conv-reference" libelle="Référence" valeur=reference/>
            <ChampTexte id="conv-signataire" libelle="Signataire côté partenaire" valeur=signataire/>
            <ChampTexte id="conv-du" libelle="Début" valeur=du genre="date" requis=true/>
            <ChampTexte id="conv-au" libelle="Fin" valeur=au genre="date" requis=true/>
            <ChampTexte id="conv-signee" libelle="Signée le" valeur=signee genre="date"/>
            <ChampTexte id="conv-assurance" libelle="Assurance valable jusqu'au" valeur=assurance genre="date"/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <div><Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer la convention"</Bouton></div>
        </form>
        <p>"Le partenaire peut suivre le nombre d'inscrits, sans aucun nom, sur la page "<a href="/web/partenaire-suivi">"/web/partenaire-suivi"</a>"."</p>
        <div class="per-carte__actions">
            <Bouton
                variante=Variante::Secondaire
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let a = session::client().partenariat_creer_acces(offre).await?;
                        code.set(Some(a.code));
                        Ok("Code créé ; l'ancien ne fonctionne plus.".to_string())
                    });
                })
            >
                "Créer un code de suivi"
            </Bouton>
            <Bouton
                variante=Variante::Discret
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().partenariat_revoquer_acces(offre).await?;
                        code.set(None);
                        Ok("Accès du partenaire retiré.".to_string())
                    });
                })
            >
                "Retirer l'accès"
            </Bouton>
        </div>
        {move || code.get().map(|c| view! {
            <p>"Code à transmettre maintenant (il ne sera plus affiché) : "<code>{c}</code></p>
        })}
    }
}
