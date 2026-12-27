//! Association sportive côté famille et élève (socle 43, lot PS4) : `/web/mon-as`. Adhésion et autorisation,
//! convocations, réponse, présences et résultats.

use ent_types::association_sportive::{MaConvocationAsDto, MonEleveAsDto};
use ent_web_ui::{
    Badge, Bouton, Confirmation, EnTetePage, EtatVide, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::*;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;

#[component]
pub fn PageMonAssociationSportive() -> impl IntoView {
    let mes = LocalResource::new(|| async { session::client().as_mes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mes.refetch()));
    view! {
        <Title text="Association sportive"/>
        <EnTetePage
            titre="Association sportive".to_string()
            sous_titre="Adhésion, convocations et résultats.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match mes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
            Some(Ok(m)) if m.eleves.is_empty() => {
                view! { <EtatVide titre="Aucun élève" message="Aucun élève n'est rattaché à votre compte."/> }.into_any()
            }
            Some(Ok(m)) => {
                let cotisation = format!("Cotisation de la saison : {}.", euros(m.cotisation_centimes));
                view! {
                    <p>{cotisation}</p>
                    {m.eleves.into_iter().map(|e| view! { <BlocEleve e=e ecriture=ecriture/> }).collect_view()}
                }.into_any()
            }
        }}
    }
}

#[component]
fn BlocEleve(e: MonEleveAsDto, ecriture: Ecriture) -> impl IntoView {
    let eleve = e.eleve_id;
    let etat = e.adhesion.as_ref().map(|a| a.etat.clone());
    let (libelle, ton) = libelle_adhesion(etat.as_deref().unwrap_or(""));
    let peut = e.peut_autoriser;
    let adherer = etat.as_deref() != Some("valide");
    let attente = etat.as_deref() == Some("attente_autorisation");
    // L'élève mineur dépose sa demande ; il ne la redépose pas tant qu'elle attend.
    let deja = e.deja_autorise && attente;
    let proposer = adherer && !deja && (peut || !attente);
    let texte = if peut {
        "Autoriser et adhérer"
    } else {
        "Demander mon adhésion"
    };
    let nom = e.eleve_libelle.clone();
    let pour_adherer = format!("{texte} : {nom}");
    let pour_retirer = format!("Retirer l'adhésion : {nom}");
    let retirable = peut && etat.is_some();
    let retirer = RwSignal::new(false);
    let titre_retrait = pour_retirer.clone();
    view! {
        <section class="per-section">
            <h2 class="vs-section-titre">{nom}</h2>
            <p><Badge libelle=libelle.to_string() ton=ton/></p>
            {deja.then(|| view! { <p>"Votre autorisation est enregistrée ; celle de l'autre titulaire est attendue."</p> })}
            {proposer.then(|| view! {
                <Bouton
                    variante=Variante::Primaire
                    libelle_accessible=pour_adherer.clone()
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let a = session::client().as_mon_adhesion(eleve).await?;
                            Ok(if a.etat == "valide" {
                                "Adhésion enregistrée.".to_string()
                            } else if peut {
                                "Votre autorisation est enregistrée ; celle de l'autre titulaire est attendue.".to_string()
                            } else {
                                "Demande envoyée : un responsable légal doit l'autoriser.".to_string()
                            })
                        });
                    })
                >
                    {texte}
                </Bouton>
            })}
            {retirable.then(|| view! {
                <Bouton
                    variante=Variante::Discret
                    libelle_accessible=pour_retirer.clone()
                    en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| retirer.set(true))
                >
                    "Retirer l'adhésion"
                </Bouton>
                <Confirmation
                    ouvert=retirer
                    id=format!("as-mon-retrait-{eleve}")
                    titre=titre_retrait.clone()
                    message="L'élève quitte ses équipes et ses convocations à venir sont annulées."
                    libelle_confirmer="Retirer l'adhésion"
                    danger=true
                    on_confirmer=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().as_mon_retrait(eleve).await?;
                            Ok("Adhésion retirée.".to_string())
                        });
                    })
                />
            })}
            <h3>"Convocations"</h3>
            {if e.convocations.is_empty() {
                view! { <p>"Aucune convocation."</p> }.into_any()
            } else {
                view! {
                    <ul class="per-liste">
                        {e.convocations.into_iter().map(|c| view! { <Convocation c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Convocation(c: MaConvocationAsDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let annulee = c.etat == "annulee";
    let quand = format!(
        "{} à {} · {}",
        date_complete(c.jour),
        c.heure_rdv.format("%H:%M"),
        c.lieu
    );
    let infos = format!("{} · {}", c.equipe_libelle, libelle_genre(&c.genre));
    let repondable = c.repondable;
    let reponse = libelle_reponse(c.reponse.as_deref());
    let presence = c.presence.as_deref().map(|p| match p {
        "present" => "Présent",
        "absent" => "Absent",
        _ => "Excusé",
    });
    let performance = c.performance.clone();
    let resultat = c.resultat.clone();
    let classement = c.classement;
    let pour_oui = format!("Confirmer la présence : {}", c.libelle);
    let pour_non = format!("Déclarer indisponible : {}", c.libelle);
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{c.libelle.clone()}</strong>
                <span class="texte-attenue">{infos}</span>
                {annulee.then(|| view! { <Badge libelle="Annulée".to_string() ton=TonEtat::Mal/> })}
            </div>
            <p>{quand}</p>
            <p class="texte-attenue">{reponse}</p>
            {presence.map(|p| view! { <p>{format!("Présence : {p}")}</p> })}
            {performance.map(|p| view! { <p>{format!("Résultat individuel : {p}")}</p> })}
            {resultat.map(|r| view! { <p>{format!("Résultat de l'équipe : {r}")}</p> })}
            {classement.map(|r| view! { <p>{format!("Classement : {r}")}</p> })}
            {repondable.then(|| view! {
                <div class="per-carte__actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=pour_oui.clone()
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().as_repondre(id, "confirme").await?;
                            Ok("Réponse enregistrée.".to_string())
                        }))>
                        "Présent"
                    </Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=pour_non.clone()
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().as_repondre(id, "indisponible").await?;
                            Ok("Réponse enregistrée.".to_string())
                        }))>
                        "Indisponible"
                    </Bouton>
                </div>
            })}
        </li>
    }
}
