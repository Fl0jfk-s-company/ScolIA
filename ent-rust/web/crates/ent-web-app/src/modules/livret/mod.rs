//! Livret scolaire du lycée (socle 23, lot B11) : `/web/livret`.
//! Le professeur rédige, la vie scolaire saisit les engagements, le chef d'établissement vise, l'élève et ses
//! responsables lisent. Le serveur juge tous les droits.

use ent_types::lsl::*;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, OptionSegment, Segmente, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

pub const ADRESSE_LIVRET: &str = "/web/livret";

/// Ce qui manque au livret d'un élève, en une phrase ; vide quand tout est prêt.
pub fn manques(e: &LslEleveDto, avis_attendu: bool) -> Vec<String> {
    let mut m = Vec::new();
    if !e.moyennes_manquantes.is_empty() {
        m.push(format!(
            "Moyenne annuelle manquante : {}",
            e.moyennes_manquantes.join(", ")
        ));
    }
    if !e.appreciations_manquantes.is_empty() {
        m.push(format!(
            "Appréciation annuelle manquante : {}",
            e.appreciations_manquantes.join(", ")
        ));
    }
    if e.avis.is_none() {
        if avis_attendu {
            m.push("Avis pour l'examen non arrêté par le conseil".to_string());
        }
    } else if e.a_revoir {
        m.push("L'avis a changé depuis le visa : à viser de nouveau".to_string());
    } else if !e.vise {
        m.push("Avis à viser".to_string());
    }
    m
}

#[component]
pub fn PageLivret() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Livret du lycée"/>
        <EnTetePage
            surtitre="Scolarité".to_string()
            titre="Livret du lycée".to_string()
            sous_titre="Appréciations annuelles, engagements, avis pour l'examen et visa, en première et terminale.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) => {
                let d = droits.get();
                if d.personnel {
                    view! { <Personnel/> }.into_any()
                } else if d.portail_famille || d.mes_absences {
                    view! { <MonLivret/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Cette page ne vous concerne pas."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn Personnel() -> impl IntoView {
    let moteur = use_droits_moteur();
    let redige = Memo::new(move |_| moteur.get().a_etablissement("lsl.saisir"));
    let section = RwSignal::new("suivi".to_string());
    view! {
        {move || if redige.get() {
            let onglets = vec![
                OptionSegment::new("redaction", "Mes appréciations"),
                OptionSegment::new("suivi", "Mes classes (professeur principal)"),
            ];
            if section.get_untracked() == "suivi" {
                section.set("redaction".to_string());
            }
            view! {
                <Segmente nom="lsl-section" legende="Vue" options=onglets valeur=section/>
                {move || if section.get() == "redaction" {
                    view! { <Redaction/> }.into_any()
                } else {
                    view! { <Suivi/> }.into_any()
                }}
            }.into_any()
        } else {
            view! { <Suivi/> }.into_any()
        }}
    }
}

#[component]
fn Redaction() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().lsl_mes_cours().await });
    // Pas de rechargement après un enregistrement : il effacerait les textes commencés pour les autres élèves.
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(cours)) if cours.is_empty() => view! { <EtatVide titre="Aucun cours de première ou de terminale cette année."/> }.into_any(),
            Some(Ok(cours)) => cours.into_iter().map(|c| view! {
                <section>
                    <h2>{c.libelle}</h2>
                    {c.eleves.into_iter().map(|e| view! { <Appreciation cours=c.cours_id e=e ecriture=ecriture/> }).collect_view()}
                </section>
            }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Appreciation(cours: Uuid, e: LslAppreciationDto, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(e.texte.clone().unwrap_or_default());
    let eleve = e.eleve_id;
    let version = RwSignal::new(e.version);
    let etat = RwSignal::new(e.etat.clone());
    let enregistrer = move |valider: bool| {
        let s = LslAppreciationSaisieDto {
            cours_id: cours,
            eleve_id: eleve,
            texte: texte.get_untracked(),
            valider,
            version: version.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().lsl_appreciation(&s).await?;
            // Le serveur numérote les versions une par une.
            version.try_set(s.version + 1);
            let code = if s.valider { "validee" } else { "brouillon" };
            etat.try_set(Some(code.to_string()));
            Ok(if s.valider {
                "Appréciation validée."
            } else {
                "Brouillon enregistré."
            }
            .to_string())
        });
    };
    let badge = move || match etat.get().as_deref() {
        Some("validee") => ("Validée", TonEtat::Ok),
        Some(_) => ("Brouillon", TonEtat::Avertissement),
        None => ("À rédiger", TonEtat::Neutre),
    };
    view! {
        <article class="ui-carte">
            <p><strong>{format!("{} {}", e.prenom, e.nom)}</strong>" · "{e.classe}" "{move || { let (libelle, ton) = badge(); view! { <Badge libelle=libelle ton=ton/> } }}</p>
            <ZoneTexte id=format!("lsl-{cours}-{eleve}") libelle=format!("Appréciation annuelle de {} {}", e.prenom, e.nom) valeur=texte aide="600 caractères au plus."/>
            <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(false))>"Enregistrer le brouillon"</Bouton>
            <Bouton desactive=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(true))>"Valider"</Bouton>
        </article>
    }
}

#[component]
fn Suivi() -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().lsl_classes().await });
    let choisie = RwSignal::new(String::new());
    view! {
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe de première ou de terminale à suivre."/> }.into_any(),
            Some(Ok(l)) => {
                if choisie.get_untracked().is_empty() {
                    choisie.set(l[0].classe_id.to_string());
                }
                let options = l.iter().map(|c| (c.classe_id.to_string(), c.libelle.clone())).collect();
                view! {
                    <Selection id="lsl-classe" libelle="Classe" valeur=choisie options=options/>
                    {move || Uuid::parse_str(&choisie.get()).ok().map(|id| view! { <Classe id=id/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Classe(id: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move { session::client().lsl_suivi(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let telecharger = move || {
        spawn_local(async move {
            match session::client().lsl_tableur(id).await {
                Ok(octets) => {
                    if let Err(m) = enregistrer_telechargement(
                        "livret-aide-saisie.csv",
                        "text/csv;charset=utf-8",
                        &octets,
                    ) {
                        ecriture.erreur.set(Some(m));
                    }
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(s)) => {
                let attendu = s.avis_attendu;
                let (controle, viser, engager, exporter) = (s.controle, s.peut_viser, s.peut_engagements, s.peut_exporter);
                let prets = s.eleves.iter().filter(|e| manques(e, attendu).is_empty()).count();
                let total = s.eleves.len();
                view! {
                    {controle.then(|| view! { <p>{format!("Livrets complets : {prets} sur {total}.")}</p> })}
                    {exporter.then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| telecharger())>"Exporter l'aide à la saisie (tableur)"</Bouton> })}
                    {s.eleves.into_iter().map(|e| view! { <Eleve e=e attendu=attendu controle=controle viser=viser engager=engager ecriture=ecriture/> }).collect_view()}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Eleve(
    e: LslEleveDto,
    attendu: bool,
    controle: bool,
    viser: bool,
    engager: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let nouveau = RwSignal::new(String::new());
    let eleve = e.eleve_id;
    let nom = format!("{} {}", e.prenom, e.nom);
    let liste_manques = manques(&e, attendu);
    let a_viser = e.avis.clone().filter(|_| viser && !e.vise);
    view! {
        <article class="ui-carte">
            <h3>{nom.clone()}</h3>
            {controle.then(|| view! {
                {e.avis.as_deref().map(|a| view! { <p>{format!("Avis pour l'examen : {}", libelle_avis(a))}" "{e.vise.then(|| view! { <Badge libelle="Visé" ton=TonEtat::Ok/> })}</p> })}
                {liste_manques.is_empty().then(|| view! { <Badge libelle="Complet" ton=TonEtat::Ok/> })}
                <ul>{liste_manques.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
            })}
            {a_viser.map(|avis| {
                let libelle = format!("Viser « {} »", libelle_avis(&avis));
                view! {
                    <Bouton desactive=ecriture.en_cours libelle_accessible=format!("{libelle} pour {nom}") on_click=Callback::new(move |_| {
                        let avis = avis.clone();
                        ecriture.lancer(async move {
                            session::client().lsl_viser(eleve, avis).await?;
                            Ok("Avis visé.".to_string())
                        });
                    })>{libelle}</Bouton>
                }
            })}
            {e.demandes.into_iter().map(|d| view! { <Demande d=d repondre=viser ecriture=ecriture/> }).collect_view()}
            <p>"Engagements et responsabilités"</p>
            <ul>
                {e.engagements.into_iter().map(|x| {
                    let id = x.id;
                    let libelle = x.libelle.clone();
                    view! {
                        <li>
                            {x.libelle}
                            {engager.then(|| view! {
                                <Bouton variante=Variante::Discret desactive=ecriture.en_cours libelle_accessible=format!("Retirer {libelle}") on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().lsl_engagement_retirer(id).await?;
                                        Ok("Engagement retiré.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {engager.then(|| view! {
                <ZoneTexte id=format!("lsl-eng-{eleve}") libelle=format!("Nouvel engagement de {nom}") valeur=nouveau/>
                <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| {
                    let texte = nouveau.get_untracked();
                    ecriture.lancer(async move {
                        session::client().lsl_engagement_ajouter(eleve, texte).await?;
                        Ok("Engagement ajouté.".to_string())
                    });
                })>"Ajouter l'engagement"</Bouton>
            })}
        </article>
    }
}

#[component]
fn Demande(d: LslDemandeDto, repondre: bool, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let id = d.id;
    let ouverte = d.reponse.is_none();
    view! {
        <blockquote>
            <p>{format!("Demande d'explication : {}", d.message)}</p>
            {d.reponse.map(|r| view! { <p>{format!("Réponse : {r}")}</p> })}
            {(repondre && ouverte).then(|| view! {
                <ZoneTexte id=format!("lsl-rep-{id}") libelle="Votre réponse" valeur=texte/>
                <Bouton desactive=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = texte.get_untracked();
                    ecriture.lancer(async move {
                        session::client().lsl_repondre(id, t).await?;
                        Ok("Réponse envoyée.".to_string())
                    });
                })>"Répondre"</Bouton>
            })}
        </blockquote>
    }
}

/// Vue de l'élève et des responsables d'un mineur.
#[component]
fn MonLivret() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().lsl_moi().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Pas de livret scolaire à consulter." message="Il concerne les élèves de première et de terminale."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|x| view! { <Mien x=x ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Mien(x: LslMoiDto, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let eleve = x.eleve_id;
    let attente = x.demandes.iter().any(|d| d.reponse.is_none());
    let vise = x.avis.is_some();
    view! {
        <section class="ui-carte">
            <h2>{format!("{} {}", x.prenom, x.nom)}</h2>
            <p>{match x.avis.as_deref() {
                Some(a) => format!("Avis pour l'examen : {}", libelle_avis(a)),
                None => "L'avis pour l'examen n'est pas encore visé par le chef d'établissement.".to_string(),
            }}</p>
            {(!x.engagements.is_empty()).then(|| view! {
                <p>"Engagements et responsabilités"</p>
                <ul>{x.engagements.into_iter().map(|e| view! { <li>{e}</li> }).collect_view()}</ul>
            })}
            {x.demandes.into_iter().map(|d| view! { <Demande d=d repondre=false ecriture=ecriture/> }).collect_view()}
            {(vise && !attente).then(|| view! {
                <ZoneTexte id=format!("lsl-moi-{eleve}") libelle="Demander une explication sur l'avis" valeur=texte/>
                <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| {
                    let t = texte.get_untracked();
                    ecriture.lancer(async move {
                        session::client().lsl_demander_explication(eleve, t).await?;
                        Ok("Demande envoyée à l'établissement.".to_string())
                    });
                })>"Envoyer la demande"</Bouton>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eleve() -> LslEleveDto {
        LslEleveDto {
            eleve_id: Uuid::nil(),
            nom: "A".into(),
            prenom: "B".into(),
            moyennes_manquantes: vec![],
            appreciations_manquantes: vec![],
            avis: Some("favorable".into()),
            vise: true,
            a_revoir: false,
            engagements: vec![],
            demandes: vec![],
        }
    }

    #[test]
    fn un_livret_complet_n_a_aucun_manque() {
        assert!(manques(&eleve(), true).is_empty());
        let mut e = eleve();
        e.vise = false;
        e.a_revoir = true;
        e.appreciations_manquantes = vec!["Philosophie".into()];
        assert_eq!(manques(&e, true).len(), 2);
        // En première, le conseil n'arrête un avis que le cas échéant.
        let mut p = eleve();
        (p.avis, p.vise) = (None, false);
        assert!(manques(&p, false).is_empty());
        assert_eq!(manques(&p, true).len(), 1);
    }
}
