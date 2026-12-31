//! Établissement public (socle 25, lot P14) : `/web/regie-publique`. Régie (nomination du régisseur par l'agent comptable,
//! versements, plafond d'encaisse), impayés transmis à l'agent comptable sur autorisation de l'ordonnateur, sommes attendues
//! des organismes payeurs. Le serveur refuse tout hors établissement public ; l'ordonnateur n'est jamais régisseur.

use chrono::NaiveDate;
use ent_types::paiements_public::{OrganismeAttenteDto, RegieDto, TransmissionDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances_comptes::SelectionFoyer;
use crate::modules::pilotage_paiements::euros;
use crate::modules::surendettement::{centimes_saisis, jour_valide};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_REGIE_PUBLIQUE: &str = "/web/regie-publique";

pub fn libelle_transmission(s: &str) -> &'static str {
    match s {
        "proposee" => "En attente de l'ordonnateur",
        "autorisee" => "Poursuite autorisée : transmise à l'agent comptable",
        "non_valeur_proposee" => "Non-valeur proposée au conseil d'administration",
        _ => "Statut inconnu",
    }
}

#[component]
pub fn PageRegiePublique() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let regie = LocalResource::new(move || {
        version.get();
        async { session::client().regie().await }
    });
    view! {
        <Title text="Régie et agent comptable"/>
        <EnTetePage titre="Établissement public : régie et agent comptable"
            sous_titre="Régie d'encaissement, impayés transmis au comptable, sommes attendues des organismes".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match regie.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la régie…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité et à la direction d'un établissement public."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regie.refetch())/> }.into_any(),
            Some(Ok(r)) => view! {
                <SectionRegie r=r ecriture=ecriture/>
                <SectionTransmissions version=version ecriture=ecriture/>
                <SectionOrganismes version=version ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

#[component]
fn SectionRegie(r: RegieDto, ecriture: Ecriture) -> impl IntoView {
    let regisseur = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let bordereau = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let nommer = move || {
        let Ok(id) = Uuid::parse_str(regisseur.get_untracked().trim()) else {
            invalide.set(Some("Indiquez l'identifiant du régisseur.".into()));
            return;
        };
        let Some(p) = centimes_saisis(&plafond.get_untracked()) else {
            invalide.set(Some("Indiquez le plafond d'encaisse en euros.".into()));
            return;
        };
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().regie_nommer(id, p).await?;
            Ok("Régisseur nommé avec votre agrément.".to_string())
        });
    };
    let verser = move || {
        let Some(m) = centimes_saisis(&montant.get_untracked()) else {
            invalide.set(Some("Indiquez le montant versé en euros.".into()));
            return;
        };
        let b = bordereau.get_untracked();
        if b.trim().is_empty() {
            invalide.set(Some("Indiquez le numéro de bordereau.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let v = session::client().regie_verser(m, b.trim()).await?;
            Ok(format!(
                "Versement n° {} de {} enregistré.",
                v.numero,
                euros(v.montant_centimes)
            ))
        });
    };
    let fin = move |_| {
        ecriture.lancer(async move {
            session::client().regie_fin().await?;
            Ok("La nomination est terminée.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="reg-titre">
            <h2 id="reg-titre" class="vs-section-titre">"Régie d'encaissement"</h2>
            {match r.nomination {
                None => view! {
                    <p>"Aucun régisseur n'est nommé. L'ordonnateur (direction) ne peut jamais l'être ; la nomination porte l'agrément de l'agent comptable."</p>
                    <ChampTexte id="reg-id".to_string() libelle="Identifiant du régisseur".to_string() valeur=regisseur requis=true/>
                    <ChampTexte id="reg-plafond".to_string() libelle="Plafond d'encaisse en euros".to_string() valeur=plafond requis=true/>
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| nommer())>"Nommer le régisseur"</Bouton>
                }.into_any(),
                Some(n) => view! {
                    <p>{format!("Régisseur nommé depuis le {}, plafond d'encaisse {}.", n.debut.format("%d/%m/%Y"), euros(n.plafond_encaisse_centimes))}</p>
                    <p><strong>{format!("Encaisse à verser : {}", euros(r.encaisse_centimes))}</strong></p>
                    {r.plafond_depasse.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="L'encaisse dépasse le plafond : verser au comptable sans attendre.".to_string()/> })}
                    <ChampTexte id="reg-montant".to_string() libelle="Montant versé en euros (le régisseur seul)".to_string() valeur=montant requis=true/>
                    <ChampTexte id="reg-bordereau".to_string() libelle="Numéro de bordereau".to_string() valeur=bordereau requis=true/>
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| verser())>"Verser au comptable"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(fin)>"Mettre fin à la nomination"</Bouton>
                    <ul>
                        {r.versements.into_iter().map(|v| view! {
                            <li>{format!("Versement n° {} du {} : {} (bordereau {})", v.numero, v.verse_le.format("%d/%m/%Y"), euros(v.montant_centimes), v.bordereau)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </section>
    }
}

#[component]
fn SectionTransmissions(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().transmissions_comptable().await }
    });
    let foyer = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let proposer = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            invalide.set(Some("Choisissez le foyer.".into()));
            return;
        };
        invalide.set(None);
        ecriture.lancer(async move {
            let t = session::client().transmission_proposer(f).await?;
            Ok(format!(
                "Transmission n° {} proposée : {} dus.",
                t.numero,
                euros(t.montant_centimes)
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="trans-titre">
            <h2 id="trans-titre" class="vs-section-titre">"Impayés transmis à l'agent comptable"</h2>
            <p>"L'ordonnateur autorise la poursuite ; à défaut, la non-valeur est proposée au conseil d'administration."</p>
            <SelectionFoyer id="trans-foyer" valeur=foyer/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| proposer())>"Proposer la transmission"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune transmission" message="Aucun impayé n'a été proposé à la transmission."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|t| view! { <CarteTransmission t=t ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn CarteTransmission(t: TransmissionDto, ecriture: Ecriture) -> impl IntoView {
    let id = t.id;
    let en_attente = t.statut == "proposee";
    let decision = RwSignal::new("autoriser".to_string());
    let motif = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let decider = move || {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Indiquez le motif de la décision.".into()));
            return;
        }
        invalide.set(None);
        let d = decision.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .transmission_decider(id, &d, m.trim())
                .await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Transmission {}", t.numero)>
            <p><strong>{format!("Transmission n° {} — {}", t.numero, t.foyer)}</strong>{format!(" — {} ({} pièce(s)) — {}", euros(t.montant_centimes), t.nb_pieces, libelle_transmission(&t.statut))}</p>
            {t.decision_motif.clone().map(|m| view! { <p>{format!("Motif : {m}")}</p> })}
            {en_attente.then(|| view! {
                <Selection id=format!("trans-dec-{id}") libelle="Décision de l'ordonnateur".to_string() valeur=decision options=vec![
                    ("autoriser".to_string(), "Autoriser la poursuite".to_string()),
                    ("non_valeur".to_string(), "Proposer la non-valeur".to_string()),
                ]/>
                <ChampTexte id=format!("trans-mot-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
                {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| decider())>"Enregistrer la décision"</Bouton>
            })}
        </div>
    }
}

#[component]
fn SectionOrganismes(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().organismes_attente().await }
    });
    let organisme = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let facture = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let ajouter = move || {
        let (o, ob) = (organisme.get_untracked(), objet.get_untracked());
        if o.trim().is_empty() || ob.trim().is_empty() {
            invalide.set(Some("Indiquez l'organisme et l'objet.".into()));
            return;
        }
        let Some(m) = centimes_saisis(&montant.get_untracked()) else {
            invalide.set(Some("Indiquez le montant attendu en euros.".into()));
            return;
        };
        let d = date.get_untracked();
        let Some(j) = jour_valide(&d)
            .then(|| NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok())
            .flatten()
        else {
            invalide.set(Some(
                "Indiquez la date de mandatement attendue (AAAA-MM-JJ).".into(),
            ));
            return;
        };
        invalide.set(None);
        let f = facture.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .organisme_attendre(o.trim(), ob.trim(), m, j, Some(f.trim()))
                .await?;
            Ok("Somme attendue enregistrée.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="org-titre">
            <h2 id="org-titre" class="vs-section-titre">"Organismes payeurs"</h2>
            <p>"Aucune relance avant le délai de mandatement ; la relance va à l'organisme, jamais à la famille ni à l'élève."</p>
            <ChampTexte id="org-nom".to_string() libelle="Organisme".to_string() valeur=organisme requis=true/>
            <ChampTexte id="org-objet".to_string() libelle="Objet".to_string() valeur=objet requis=true/>
            <ChampTexte id="org-montant".to_string() libelle="Montant attendu en euros".to_string() valeur=montant requis=true/>
            <ChampTexte id="org-date".to_string() libelle="Mandatement attendu le (AAAA-MM-JJ)".to_string() valeur=date requis=true/>
            <ChampTexte id="org-facture".to_string() libelle="Numéro de la facture réglée (la famille n'est plus relancée sur ce montant)".to_string() valeur=facture/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ajouter())>"Enregistrer la somme attendue"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien d'attendu" message="Aucune somme n'est attendue d'un organisme."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|o| view! { <LigneOrganisme o=o ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneOrganisme(o: OrganismeAttenteDto, ecriture: Ecriture) -> impl IntoView {
    let id = o.id;
    let recu = o.recu_le.is_some();
    let marquer = move |_| {
        ecriture.lancer(async move {
            session::client().organisme_recu(id).await?;
            Ok("Réception enregistrée.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Organisme {}", o.numero)>
            <p><strong>{format!("{} — {}", o.organisme, o.objet)}</strong>{format!(" — {} attendus avant le {}", euros(o.montant_centimes), o.mandatement_attendu_le.format("%d/%m/%Y"))}</p>
            {o.facture_numero.clone().map(|n| view! { <p class="texte-attenue">{format!("Facture {n}")}</p> })}
            {o.recu_le.map(|d| view! { <p>{format!("Reçu le {}.", d.format("%d/%m/%Y"))}</p> })}
            {o.relance_organisme_possible.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Le délai est dépassé : relancer l'organisme.".to_string()/>
                <p><a href=format!("/web/api/paiements/public/organismes/{id}/relance.pdf") rel="external">"Courrier de relance à l'organisme"</a></p>
            })}
            {(!recu).then(|| view! {
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(marquer)>"Marquer comme reçu"</Bouton>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles() {
        assert_eq!(
            libelle_transmission("proposee"),
            "En attente de l'ordonnateur"
        );
        assert!(libelle_transmission("non_valeur_proposee").contains("conseil d'administration"));
    }
}
