//! Prélèvements SEPA (socle 25, lots P3a et P3b) : comptabilité `/web/prelevements` (créancier à deux validateurs,
//! pré-notifications prouvées, lots mensuels : préparation, contrôle, validation, fichier pain.008, remise, constat
//! d'exécution) et espace famille `/web/mes-prelevements` (les pré-notifications reçues, avec le jour et les montants
//! annoncés). Atteints depuis les pages « Mandats » et « Factures », sans entrée de menu propre. Le serveur décide
//! (droits, seconde validation, délais, contrôle du fichier) ; l'écran n'affiche jamais un IBAN complet.

mod demandes;
mod modele;

use ent_types::paiements_prelevements::{
    AdresseCreancierDto, CreancierDto, LotDetailDto, LotDto, PrenotificationDto, PreparerLotBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::attestations::modele::analyser_date;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    actions_lot, creancier_recevable, euros, libelle_ecart, libelle_etat_creancier,
    libelle_statut_lot, libelle_statut_prenotification, lien_telechargement, mois_recevable,
    synthese_lot, ton_etat_creancier, ton_statut_lot, ton_statut_prenotification,
};

pub const ADRESSE_PRELEVEMENTS: &str = "/web/prelevements";
pub const ADRESSE_MES_PRELEVEMENTS: &str = "/web/mes-prelevements";

// ── Famille ────────────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PagePrelevementsFamille() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().prenotifications().await });
    view! {
        <Title text="Mes prélèvements annoncés"/>
        <EnTetePage titre="Mes prélèvements annoncés"
            sous_titre="Avant chaque prélèvement, l'établissement vous annonce les dates et les montants".to_string()/>
        <p><a href="/web/mes-mandats">"Gérer mes mandats de prélèvement"</a></p>
        <super::incidents_prelevement::SectionIncidentsFamille/>
        <super::recouvrement::SectionCreditsFamille/>
        <demandes::SectionDemandesFamille/>
        <super::plans_apurement::SectionPlanFamille/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des annonces…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune annonce" message="Aucun prélèvement ne vous a été annoncé pour le moment."/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| view! { <CartePrenotification p=p ecriture=None/> }).collect_view().into_any(),
        }}
    }
}

// ── Comptabilité ───────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PagePrelevementsPersonnel() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let creanciers = LocalResource::new(move || {
        version.get();
        async { session::client().creanciers().await }
    });
    view! {
        <Title text="Prélèvements"/>
        <EnTetePage titre="Prélèvements SEPA"
            sous_titre="Créancier, pré-notifications, lots mensuels et fichier de remise à la banque".to_string()/>
        <p><a href="/web/mandats">"Voir les mandats de prélèvement"</a></p>
        <p><a href="/web/incidents-prelevement">"Incidents de prélèvement (rejets, retours, remboursements)"</a></p>
        <p><a href="/web/plans-apurement">"Plans d'apurement, dossiers de recouvrement et impayés"</a></p>
        <p><a href="/web/recouvrement">"Recouvrement : situations des foyers, crédits et remboursements"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match creanciers.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des prélèvements…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| creanciers.refetch())/> }.into_any(),
            Some(Ok(c)) => view! {
                <SectionCreancier creanciers=c ecriture=ecriture/>
                <demandes::SectionDemandesPersonnel/>
                <SectionPrenotifications version=version ecriture=ecriture/>
                <SectionLots version=version ecriture=ecriture/>
                <crate::modules::echanges_ecrans::RetourBanque/>
            }.into_any(),
        }}
    }
}

#[component]
fn SectionCreancier(creanciers: Vec<CreancierDto>, ecriture: Ecriture) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let ics = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let bic = RwSignal::new(String::new());
    let rue = RwSignal::new(String::new());
    let cp = RwSignal::new(String::new());
    let ville = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let proposer = move || {
        let (n, i, ib, b, r, c, v) = (
            nom.get_untracked(),
            ics.get_untracked(),
            iban.get_untracked(),
            bic.get_untracked(),
            rue.get_untracked(),
            cp.get_untracked(),
            ville.get_untracked(),
        );
        if let Err(e) = creancier_recevable(&n, &i, &ib, &r, &c, &v) {
            invalide.set(Some(e.to_string()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let adresse = AdresseCreancierDto {
                rue: r.trim().to_string(),
                numero: None,
                code_postal: c.trim().to_string(),
                ville: v.trim().to_string(),
                pays: None,
            };
            let bic = b.trim().to_string();
            let bic = (!bic.is_empty()).then_some(bic);
            session::client()
                .creancier_proposer(n.trim(), i.trim(), &ib, bic.as_deref(), &adresse)
                .await?;
            Ok(
                "Créancier proposé : une autre personne de la comptabilité doit le valider."
                    .to_string(),
            )
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="prel-creancier">
            <h2 id="prel-creancier" class="vs-section-titre">"Créancier"</h2>
            <p>"Le compte qui reçoit les prélèvements. Toute nouvelle version est validée par une seconde personne ; après un changement de compte, elle n'est utilisable qu'au bout de 24 heures."</p>
            {if creanciers.is_empty() {
                view! { <EtatVide titre="Aucun créancier" message="Proposez le créancier ci-dessous pour pouvoir préparer des lots."/> }.into_any()
            } else {
                creanciers.into_iter().map(|c| view! { <CarteCreancier c=c ecriture=ecriture/> }).collect_view().into_any()
            }}
            <h3 class="vs-section-titre">"Proposer une version"</h3>
            <ChampTexte id="prel-nom".to_string() libelle="Nom du créancier".to_string() valeur=nom requis=true/>
            <ChampTexte id="prel-ics".to_string() libelle="Identifiant créancier SEPA (ICS)".to_string() valeur=ics requis=true/>
            <ChampTexte id="prel-iban".to_string() libelle="IBAN".to_string() valeur=iban requis=true/>
            <ChampTexte id="prel-bic".to_string() libelle="BIC (facultatif)".to_string() valeur=bic requis=false/>
            <ChampTexte id="prel-rue".to_string() libelle="Rue".to_string() valeur=rue requis=true/>
            <ChampTexte id="prel-cp".to_string() libelle="Code postal".to_string() valeur=cp requis=true/>
            <ChampTexte id="prel-ville".to_string() libelle="Ville".to_string() valeur=ville requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| proposer())>"Proposer"</Bouton>
        </section>
    }
}

#[component]
fn CarteCreancier(c: CreancierDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let motif = RwSignal::new(String::new());
    let attend = c.etat == "en_attente_second";
    let valider = move || {
        ecriture.lancer(async move {
            session::client().creancier_valider(id).await?;
            Ok("Créancier validé.".to_string())
        });
    };
    let refuser = move || {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().creancier_refuser(id, m.trim()).await?;
            Ok("Proposition refusée.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Créancier version {}", c.version)>
            <p>
                <Badge libelle=libelle_etat_creancier(&c.etat).to_string() ton=ton_etat_creancier(&c.etat)/>
                " "<strong>{c.nom.clone()}</strong>" — version "{c.version}
            </p>
            <p>"ICS "{c.ics.clone()}" — compte "<strong>{c.iban_masque.clone()}</strong></p>
            {c.motif.clone().map(|m| view! { <p class="texte-attenue">"Motif : "{m}</p> })}
            {(c.etat == "actif" && !c.utilisable).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre=match c.utilisable_des {
                    Some(d) => format!("Nouveau compte : utilisable à partir du {}.", d.format("%d/%m/%Y à %H:%M")),
                    None => "Nouveau compte : délai de 24 heures en cours.".to_string(),
                }/>
            })}
            {attend.then(|| view! {
                <div class="rangee">
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| valider())>"Valider (seconde personne)"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| refuser())>"Refuser"</Bouton>
                </div>
                <ChampTexte id=format!("prel-creancier-motif-{id}") libelle="Motif du refus".to_string() valeur=motif requis=false/>
            })}
        </div>
    }
}

#[component]
fn SectionPrenotifications(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().prenotifications().await }
    });
    view! {
        <section class="pile carte" aria-labelledby="prel-prenotifications">
            <h2 id="prel-prenotifications" class="vs-section-titre">"Pré-notifications"</h2>
            <p>"Aucun prélèvement ne part sans une annonce prouvée (en ligne et par e-mail, ou par courrier) au moins 14 jours avant."</p>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    let r = session::client().prenotifications_preparer().await?;
                    Ok(format!(
                        "{} pré-notification(s) créée(s), {} prouvée(s), {} à remettre, {} foyer(s) écarté(s).",
                        r.creees, r.prouvees, r.a_remettre, r.ecartes.len()
                    ))
                }))>"Préparer les pré-notifications"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des pré-notifications…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune pré-notification" message="Aucune annonce n'a encore été préparée."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|p| view! { <CartePrenotification p=p ecriture=Some(ecriture)/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn CartePrenotification(p: PrenotificationDto, ecriture: Option<Ecriture>) -> impl IntoView {
    let id = p.id;
    let jour = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let a_remettre = p.statut == "a_remettre";
    let annulable = p.statut != "annulee";
    let courrier = move |e: Ecriture| {
        let (j, r) = (jour.get_untracked(), reference.get_untracked());
        e.lancer(async move {
            session::client()
                .prenotification_courrier(id, j.trim(), r.trim())
                .await?;
            Ok("Remise par courrier enregistrée.".to_string())
        });
    };
    let annuler = move |e: Ecriture| {
        let m = motif.get_untracked();
        e.lancer(async move {
            session::client()
                .prenotification_annuler(id, m.trim())
                .await?;
            Ok("Pré-notification annulée.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Pré-notification {}", p.foyer)>
            <p>
                <Badge libelle=libelle_statut_prenotification(&p.statut).to_string() ton=ton_statut_prenotification(&p.statut)/>
                " "<strong>{p.foyer.clone()}</strong>" — "
                {if p.nature == "annuelle" { "annonce annuelle" } else { "annonce spécifique" }}
                " — mandat "{p.rum.clone()}
            </p>
            <ul>
                {p.echeances.iter().map(|e| view! {
                    <li>{format!("{} — {} : {} le {}", e.facture_numero, e.libelle, euros(e.montant_centimes), e.date_prevue.format("%d/%m/%Y"))}</li>
                }).collect_view()}
            </ul>
            {p.remise_prouvee_le.map(|d| view! { <p class="texte-attenue">{format!("Remise prouvée le {}.", d.format("%d/%m/%Y"))}</p> })}
            {p.courrier_reference.clone().map(|r| view! { <p class="texte-attenue">"Courrier : "{r}</p> })}
            {ecriture.map(|e| view! {
                {a_remettre.then(|| view! {
                    <ChampTexte id=format!("prel-courrier-jour-{id}") libelle="Jour de remise du courrier (AAAA-MM-JJ)".to_string() valeur=jour requis=false/>
                    <ChampTexte id=format!("prel-courrier-ref-{id}") libelle="Référence (recommandé, accusé…)".to_string() valeur=reference requis=false/>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || e.en_cours.get())
                        on_click=Callback::new(move |_| courrier(e))>"Attester la remise par courrier"</Bouton>
                })}
                {annulable.then(|| view! {
                    <ChampTexte id=format!("prel-prenotif-motif-{id}") libelle="Motif d'annulation".to_string() valeur=motif requis=false/>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || e.en_cours.get())
                        on_click=Callback::new(move |_| annuler(e))>"Annuler"</Bouton>
                })}
            })}
        </div>
    }
}

#[component]
fn SectionLots(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let mois = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().lots().await }
    });
    let preparer = move || {
        let m = mois.get_untracked();
        if !mois_recevable(&m) {
            invalide.set(Some("Indiquez le mois au format AAAA-MM.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let d = session::client().lot_preparer(m.trim()).await?;
            Ok(format!("Lot préparé : {}.", synthese_lot(&d.lot)))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="prel-lots">
            <h2 id="prel-lots" class="vs-section-titre">"Lots mensuels"</h2>
            <p>"Un lot regroupe les prélèvements d'un mois. Chaque foyer écarté est expliqué ; le fichier n'est produit qu'après validation."</p>
            <ChampTexte id="prel-mois".to_string() libelle="Mois (AAAA-MM)".to_string() valeur=mois requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| preparer())>"Préparer le lot"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des lots…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun lot" message="Aucun lot n'a encore été préparé."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|lot| view! { <CarteLot lot=lot ecriture=ecriture ouvert=ouvert/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn CarteLot(lot: LotDto, ecriture: Ecriture, ouvert: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = lot.id;
    let numero = lot.numero;
    let motif = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let depot = RwSignal::new(String::new());
    let attester = RwSignal::new(false);
    let fichier = RwSignal::new(None::<String>);
    let actions = actions_lot(&lot.statut, lot.fichier.is_some());
    let geste = move |message: &'static str, quel: u8| {
        let (m, r) = (motif.get_untracked(), reference.get_untracked());
        let depose_le = match analyser_date(&depot.get_untracked()) {
            Ok(d) => d,
            Err(e) if quel == 1 => return ecriture.erreur.set(Some(e)),
            Err(_) => None,
        };
        ecriture.lancer(async move {
            let c = session::client();
            match quel {
                0 => {
                    c.lot_valider(id).await?;
                }
                1 => {
                    let r = r.trim().to_string();
                    c.lot_remettre(id, (!r.is_empty()).then_some(r.as_str()), depose_le)
                        .await?;
                }
                2 => {
                    let e = c.lot_constater(id).await?;
                    return Ok(format!(
                        "{} prélèvement(s) constaté(s) pour {}{}.",
                        e.executes,
                        euros(e.montant_centimes),
                        if e.sans_releve {
                            " (sans relevé bancaire, mention au journal)"
                        } else {
                            ""
                        }
                    ));
                }
                _ => {
                    c.lot_annuler(id, m.trim(), actions.attester_non_depot)
                        .await?;
                }
            }
            Ok(message.to_string())
        });
    };
    let produire = move || {
        ecriture.lancer(async move {
            let xml = session::client().lot_fichier(id).await?;
            fichier.set(Some(xml));
            Ok(
                "Fichier produit et contrôlé : enregistrez-le puis déposez-le à la banque."
                    .to_string(),
            )
        });
    };
    let detail = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            match o {
                Some(i) if i == id => Some(session::client().lot_detail(i).await),
                _ => None,
            }
        }
    });
    view! {
        <div class="pile carte" role="group" aria-label=format!("Lot {numero}")>
            <p>
                <Badge libelle=libelle_statut_lot(&lot.statut).to_string() ton=ton_statut_lot(&lot.statut)/>
                " "<strong>{format!("Lot {numero} — {}", lot.mois.format("%m/%Y"))}</strong>
                " — "{lot.creancier_nom.clone()}
            </p>
            <p>{synthese_lot(&lot)}</p>
            {lot.controle.alertes.iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a.clone()/> }).collect_view()}
            {lot.annule_motif.clone().map(|m| view! { <p class="texte-attenue">"Annulé : "{m}</p> })}
            {lot.fichier.clone().map(|f| view! {
                <p class="texte-attenue">{format!("Fichier {} — {} transaction(s), {} — contrôle : {}", f.nom_fichier, f.nb_transactions, euros(f.somme_centimes), f.controle)}
                    {f.remis_le.map(|d| format!(" — remis le {}", d.format("%d/%m/%Y")))}</p>
            })}
            <div class="rangee">
                <Bouton variante=Variante::Secondaire
                    on_click=Callback::new(move |_| ouvert.update(|o| *o = if *o == Some(id) { None } else { Some(id) }))>
                    "Voir le détail"
                </Bouton>
                {actions.valider.then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("Lot validé.", 0))>"Valider le lot"</Bouton>
                })}
                {actions.fichier.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| produire())>"Produire le fichier"</Bouton>
                })}
                {actions.remettre.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("Remise à la banque enregistrée.", 1))>"Attester le dépôt à la banque"</Bouton>
                })}
                {actions.constater.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("", 2))>"Constater l'exécution"</Bouton>
                })}
                {actions.annuler.then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| if actions.attester_non_depot { attester.set(true) } else { geste("Lot annulé.", 3) })>"Annuler le lot"</Bouton>
                })}
            </div>
            {actions.attester_non_depot.then(|| view! {
                <Confirmation ouvert=attester id=format!("prel-lot-attester-{id}") titre="Ce fichier n'a pas été déposé à la banque ?"
                    message="Le fichier de ce lot a été produit. En annulant, vous attestez qu'il n'a pas été déposé et qu'il ne le sera pas : sinon les familles seraient prélevées deux fois. L'attestation est inscrite au journal. S'il a déjà été déposé, renoncez et indiquez la date du dépôt."
                    libelle_confirmer="J'atteste, annuler le lot" libelle_annuler="Renoncer" danger=true
                    on_confirmer=Callback::new(move |_| geste("Lot annulé.", 3))/>
            })}
            {actions.remettre.then(|| view! {
                <ChampTexte id=format!("prel-lot-ref-{id}") libelle="Référence du dépôt (facultatif)".to_string() valeur=reference requis=false/>
                <ChampTexte id=format!("prel-lot-depot-{id}") libelle="Dépôt déjà fait le (JJ/MM/AAAA ; vide : aujourd'hui)".to_string() valeur=depot requis=false/>
            })}
            {actions.annuler.then(|| view! {
                <ChampTexte id=format!("prel-lot-motif-{id}") libelle="Motif d'annulation".to_string() valeur=motif requis=false/>
            })}
            {move || fichier.get().map(|xml| {
                let lien = lien_telechargement(&xml, "application/xml");
                view! { <p><a href=lien download=format!("prelevements-lot-{numero}.xml")>{format!("Enregistrer prelevements-lot-{numero}.xml")}</a></p> }
            })}
            {move || detail.get().flatten().map(|r| match r {
                Ok(d) => view! { <DetailLot d=d ecriture=ecriture/> }.into_any(),
                Err(e) => view! { <Alerte niveau=Niveau::Erreur titre=e.to_string()/> }.into_any(),
            })}
        </div>
    }
}

#[component]
fn DetailLot(d: LotDetailDto, ecriture: Ecriture) -> impl IntoView {
    // PAY-132 : un lot ne se modifie pas, il se refait sans la famille (et sans celles déjà retirées).
    let retirable = d.lot.statut == "prepare" && d.lot.fichier.is_none();
    let id_lot = d.lot.id;
    let mois = StoredValue::new(d.lot.mois.format("%Y-%m").to_string());
    let serie = StoredValue::new(d.lot.serie.clone());
    let deja: Vec<Uuid> = d
        .ecartes
        .iter()
        .filter(|e| e.code == "retire_a_la_main")
        .map(|e| e.foyer_id)
        .collect();
    let deja = StoredValue::new(deja);
    let retirer = move |foyer: Uuid| {
        let mut exclus = deja.get_value();
        exclus.push(foyer);
        let b = PreparerLotBody {
            mois: mois.get_value(),
            serie: Some(serie.get_value()),
            exclure_foyers: exclus,
        };
        ecriture.lancer(async move {
            let c = session::client();
            c.lot_annuler(id_lot, "famille retirée du lot à la main", false)
                .await?;
            c.lot_refaire(&b).await?;
            Ok("Lot refait sans cette famille.".to_string())
        });
    };
    view! {
        <div class="pile">
            <h3 class="vs-section-titre">"Prélèvements du lot"</h3>
            {if d.lignes.is_empty() {
                view! { <p class="texte-attenue">"Aucun prélèvement dans ce lot."</p> }.into_any()
            } else {
                view! {
                    <ul>
                        {d.lignes.iter().map(|l| {
                            let foyer = l.foyer_id;
                            let nom = format!("Retirer {} de ce lot", l.foyer);
                            view! {
                                <li>
                                    {format!("{} — {} — {} — {} le {} ({})",
                                        l.foyer, l.facture_numero, l.iban_masque, euros(l.montant_centimes),
                                        l.date_execution.format("%d/%m/%Y"), l.sequence)}
                                    {retirable.then(|| view! {
                                        " "
                                        <Bouton variante=Variante::Discret taille=ent_web_ui::Taille::Compacte libelle_accessible=nom
                                            on_click=Callback::new(move |_| retirer(foyer))>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {(!d.ecartes.is_empty()).then(|| view! {
                <h3 class="vs-section-titre">"Foyers écartés"</h3>
                <ul>
                    {d.ecartes.iter().map(|e| view! {
                        <li>{format!("{} — {} : {}", e.foyer, libelle_ecart(&e.code), e.motif)}</li>
                    }).collect_view()}
                </ul>
            })}
        </div>
    }
}
