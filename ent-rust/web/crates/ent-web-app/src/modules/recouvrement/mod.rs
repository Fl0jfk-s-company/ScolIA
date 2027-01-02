//! Recouvrement et remboursements (socle 25, lots P6a et P7) : comptabilité `/web/recouvrement` (situations des foyers qui
//! suspendent les relances, alertes de prescription à 18 mois, crédits et remboursements avec N3 et seconde validation) et bloc
//! « Mes crédits » de l'espace famille `/web/mes-prelevements` (imputer sur une pièce à venir ou demander le remboursement).
//! Le serveur décide (droits, seuils, cloisonnement) ; l'écran n'affiche jamais un IBAN en clair.

mod modele;

pub use modele::{euros, le_jour, remise_retenue};

use ent_types::paiements_recouvrement::{
    CreditDto, CreditFamilleDto, DeclarationCautionDto, RemboursementDto, SituationDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::finances_comptes::SelectionFoyer;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    consigne_second_regard, jour_valide, libelle_mode, libelle_statut, libelle_statut_famille,
    libelle_valider, montant_en_centimes, ton_statut, ORIGINES, SITUATIONS,
};

pub const ADRESSE_RECOUVREMENT: &str = "/web/recouvrement";

// ── Famille ────────────────────────────────────────────────────────────────────────────────────────────────────

/// Bloc « Mes crédits » : le reste dû à la famille, imputation sur une pièce à venir (acceptée par le payeur) ou remboursement.
#[component]
pub fn SectionCreditsFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mes_credits().await }
    });
    let comptes = LocalResource::new(move || {
        version.get();
        async { session::client().finances_famille().await }
    });
    view! {
        <section class="pile" aria-labelledby="credits-famille">
            <h2 id="credits-famille" class="vs-section-titre">"Mes crédits"</h2>
            <p><a href="/web/mes-ibans">"Gérer mes comptes de remboursement (IBAN signé)"</a></p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos crédits…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun crédit : rien ne vous est dû."</p> }.into_any(),
                Some(Ok(l)) => {
                    let pieces: Vec<(Uuid, String)> = comptes
                        .get()
                        .and_then(|r| r.ok())
                        .map(|e| e.comptes.into_iter().flat_map(|c| c.factures).filter(|f| f.type_piece == "facture" && f.statut == "emise" && f.reste_centimes > 0)
                            .map(|f| (f.id, format!("{} — {} — reste {}", f.numero, f.libelle, euros(f.reste_centimes)))).collect())
                        .unwrap_or_default();
                    l.into_iter().map(|c| view! { <CarteCreditFamille c=c pieces=pieces.clone() ecriture=ecriture/> }).collect_view().into_any()
                }
            }}
        </section>
    }
}

#[component]
fn CarteCreditFamille(
    c: CreditFamilleDto,
    pieces: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.id;
    let piece = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let a_du_reste = c.reste_centimes > 0;
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "— pièce à venir —".to_string()))
            .chain(pieces.iter().map(|(i, l)| (i.to_string(), l.clone())))
            .collect();
    let imputer = move || {
        let Ok(f) = Uuid::parse_str(&piece.get_untracked()) else {
            invalide.set(Some(
                "Choisissez la pièce sur laquelle imputer votre crédit.".into(),
            ));
            return;
        };
        invalide.set(None);
        ecriture.lancer(async move {
            let r = session::client().mon_credit_imputer(id, f).await?;
            Ok(format!(
                "{} imputés sur votre pièce.",
                euros(r.montant_centimes)
            ))
        });
    };
    let rembourser = move |mode: &'static str| {
        ecriture.lancer(async move {
            session::client().mon_credit_rembourser(id, mode).await?;
            Ok("Votre demande de remboursement est enregistrée.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Crédit {}", c.libelle_origine)>
            <p><strong>{euros(c.reste_centimes)}</strong>{format!(" — {} — {}", c.libelle_origine, c.foyer)}</p>
            {c.remboursements.iter().map(|r| view! {
                <p class="texte-attenue">{format!("Remboursement de {} : {}", euros(r.montant_centimes), libelle_statut_famille(&r.statut))}
                    {r.execute_le.map(|d| format!(" (le {})", d.format("%d/%m/%Y")))}</p>
            }).collect_view()}
            {a_du_reste.then(|| view! {
                <p>"Vous choisissez : imputer ce crédit sur une pièce à venir, ou être remboursé. Rien n'est imputé sans votre accord."</p>
                {(!pieces.is_empty()).then(|| view! {
                    <Selection id=format!("cred-piece-{id}") libelle="Imputer sur".to_string() valeur=piece options=options.clone()/>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| imputer())>"Imputer sur cette pièce"</Bouton>
                })}
                <div class="rangee">
                    {c.iban_masque.clone().map(|m| view! {
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| rembourser("virement"))>{format!("Me rembourser par virement ({m})")}</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| rembourser("cheque"))>"Me rembourser par chèque"</Bouton>
                </div>
            })}
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}

// ── Comptabilité ───────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PageRecouvrement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let situations = LocalResource::new(move || {
        version.get();
        async { session::client().situations_recouvrement(false).await }
    });
    let alertes = LocalResource::new(move || {
        version.get();
        async { session::client().alertes_prescription().await }
    });
    let credits = LocalResource::new(move || {
        version.get();
        async { session::client().credits_registre().await }
    });
    let bourses = LocalResource::new(move || {
        version.get();
        async { session::client().bourses_a_verser().await }
    });
    view! {
        <Title text="Recouvrement et remboursements"/>
        <EnTetePage titre="Recouvrement et remboursements"
            sous_titre="Situations des foyers, prescription, crédits à restituer : rien ne part sans votre décision".to_string()/>
        <p><a href="/web/prelevements">"Retour aux prélèvements"</a></p>
        <p><a href="/web/lots-remboursement">"Lots de virements de remboursement"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match situations.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| situations.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <FormulaireSituation ecriture=ecriture/>
                <section class="pile" aria-labelledby="rec-situations">
                    <h2 id="rec-situations" class="vs-section-titre">"Situations des foyers"</h2>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucune situation" message="Aucune situation n'a été posée sur un foyer."/> }.into_any()
                    } else {
                        l.into_iter().map(|s| view! { <CarteSituation s=s ecriture=ecriture/> }).collect_view().into_any()
                    }}
                </section>
            }.into_any(),
        }}
        {move || alertes.get().and_then(|r| r.ok()).filter(|a| !a.is_empty()).map(|a| view! {
            <section class="pile" aria-labelledby="rec-prescription">
                <h2 id="rec-prescription" class="vs-section-titre">"Alertes de prescription (18 mois)"</h2>
                {a.into_iter().map(|x| view! {
                    <Alerte niveau=Niveau::Avertissement
                        titre=format!("{} — pièce {} : {} dus, échéance du {} ({} mois)", x.foyer, x.numero_facture, euros(x.reste_centimes), x.echeance.format("%d/%m/%Y"), x.mois_ecoules)/>
                }).collect_view()}
            </section>
        })}
        <FormulaireCredit ecriture=ecriture/>
        {move || bourses.get().and_then(|r| r.ok()).filter(|b| !b.is_empty()).map(|b| view! {
            <section class="pile" aria-labelledby="rec-bourses">
                <h2 id="rec-bourses" class="vs-section-titre">"Bourses à verser aux familles"</h2>
                {b.into_iter().map(|x| {
                    let (source, nature, sans_foyer) = (x.source_id, x.nature.clone(), x.foyer_id.is_none());
                    let verser = move || {
                        let nature = nature.clone();
                        ecriture.lancer(async move {
                            session::client().bourse_verser(&nature, source).await?;
                            Ok("Crédit créé : une seconde personne le valide.".to_string())
                        });
                    };
                    view! {
                        <div class="pile carte" role="group" aria-label=x.libelle.clone()>
                            <p><strong>{x.eleve.clone()}</strong>{format!(" — {} — {}", x.libelle, euros(x.montant_centimes))}</p>
                            {if sans_foyer {
                                view! { <p class="texte-attenue">"Bénéficiaire incertain : saisissez le crédit à la main sur le bon foyer."</p> }.into_any()
                            } else {
                                view! { <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                                    on_click=Callback::new(move |_| verser())>"Porter au crédit de la famille"</Bouton> }.into_any()
                            }}
                        </div>
                    }
                }).collect_view()}
            </section>
        })}
        {move || match credits.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des crédits…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| credits.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <section class="pile" aria-labelledby="rec-credits">
                    <h2 id="rec-credits" class="vs-section-titre">"Crédits des familles"</h2>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun crédit" message="Reprenez les trop-perçus et les avoirs non imputés pour les voir ici."/> }.into_any()
                    } else {
                        l.into_iter().map(|c| view! { <CarteCredit c=c ecriture=ecriture/> }).collect_view().into_any()
                    }}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn FormulaireSituation(ecriture: Ecriture) -> impl IntoView {
    let foyer = RwSignal::new(String::new());
    let code = RwSignal::new("difficulte".to_string());
    let motif = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let poser = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            invalide.set(Some("Choisissez le foyer.".into()));
            return;
        };
        let (c, m) = (code.get_untracked(), motif.get_untracked());
        if m.trim().is_empty() {
            invalide.set(Some("Un motif est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let s = session::client().situation_ouvrir(f, &c, m.trim()).await?;
            Ok(format!(
                "Situation « {} » posée sur {}.",
                s.libelle, s.foyer
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="rec-situation-form">
            <h2 id="rec-situation-form" class="vs-section-titre">"Poser une situation sur un foyer"</h2>
            <p>"La situation est choisie par la comptabilité, jamais déduite. Hors « oubli », elle suspend les relances du foyer jusqu'à sa clôture."</p>
            <SelectionFoyer id="rec-foyer" valeur=foyer/>
            <Selection id="rec-code".to_string() libelle="Situation".to_string() valeur=code
                options=SITUATIONS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
            <ChampTexte id="rec-motif".to_string() libelle="Motif".to_string() valeur=motif requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| poser())>"Poser la situation"</Bouton>
        </section>
    }
}

#[component]
fn CarteSituation(s: SituationDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let motif = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let ouverte = s.fin.is_none();
    let clore = move || {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Un motif de clôture est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().situation_clore(id, m.trim()).await?;
            Ok("Situation close : les relances peuvent reprendre.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Situation {}", s.numero)>
            <p>
                <Badge libelle=s.libelle.clone() ton=if ouverte { ent_web_ui::TonEtat::Avertissement } else { ent_web_ui::TonEtat::Neutre }/>
                " "<strong>{s.foyer.clone()}</strong>
                {format!(" — depuis le {}", s.debut.format("%d/%m/%Y"))}
                {s.fin.map(|d| format!(", close le {}", d.format("%d/%m/%Y")))}
            </p>
            <p class="texte-attenue">{s.motif.clone()}{s.suspend_relances.then_some(" — relances suspendues")}</p>
            {s.motif_cloture.clone().map(|m| view! { <p class="texte-attenue">"Clôture : "{m}</p> })}
            {ouverte.then(|| view! {
                <ChampTexte id=format!("rec-clore-{id}") libelle="Motif de clôture".to_string() valeur=motif requis=false/>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| clore())>"Clore la situation"</Bouton>
            })}
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}

/// Ce que le foyer a versé au titre d'une caution, et la déclaration d'une caution reçue hors de l'ENT.
/// Une déclaration faite à la main : annulable avec motif tant que la somme n'a pas été rendue.
#[component]
fn LigneDeclaration(
    declaration: DeclarationCautionDto,
    relu: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = declaration.id;
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let phrase = format!(
        "Déclarée le {} : {} ({})",
        declaration.declaree_le.format("%d/%m/%Y"),
        euros(declaration.montant_centimes),
        declaration.motif
    );
    let annuler = move || {
        let t = motif.get_untracked().trim().to_string();
        if t.chars().count() < 3 {
            return erreur.set(Some(
                "Un motif d'au moins trois caractères est obligatoire.".into(),
            ));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .caution_annuler_declaration(id, &t)
                .await?;
            relu.update(|v| *v += 1);
            Ok("Déclaration annulée : elle reste au journal et ne compte plus.".to_string())
        });
    };
    match declaration.annulation_motif {
        Some(m) => view! { <p class="texte-attenue">{format!("{phrase} — annulée : {m}")}</p> }.into_any(),
        None => view! {
            <details>
                <summary>{phrase}</summary>
                <ChampTexte id=format!("cred-caution-annul-{id}") libelle="Pourquoi l'annuler (ex. montant mal saisi)".to_string() valeur=motif/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| annuler())>"Annuler cette déclaration"</Bouton>
            </details>
        }.into_any(),
    }
}

#[component]
fn CautionRecue(foyer: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let relu = RwSignal::new(0u32);
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let etat = LocalResource::new(move || {
        relu.get();
        let id = Uuid::parse_str(foyer.get().trim()).ok();
        async move {
            match id {
                Some(id) => session::client().caution_foyer(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let declarer = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            return;
        };
        let m = match montant_en_centimes(&montant.get_untracked()) {
            Ok(m) => m,
            Err(e) => return erreur.set(Some(e.to_string())),
        };
        let t = motif.get_untracked().trim().to_string();
        if t.chars().count() < 3 {
            return erreur.set(Some(
                "Un motif d'au moins trois caractères est obligatoire.".into(),
            ));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().caution_declarer(f, m, &t).await?;
            relu.update(|v| *v += 1);
            montant.set(String::new());
            motif.set(String::new());
            Ok(format!("Caution de {} déclarée reçue.", euros(m)))
        });
    };
    view! {
        {move || etat.get().and_then(Result::ok).flatten().map(|c| view! {
            <p>
                <strong>{format!("Caution à rendre au plus : {}", euros(c.disponible_centimes))}</strong>
                {format!(" — encaissée {}, déclarée hors ENT {}, déjà rendue {}", euros(c.encaissee_centimes), euros(c.declaree_centimes), euros(c.rendue_centimes))}
            </p>
            <details>
                <summary>"Déclarer une caution reçue hors de l'ENT"</summary>
                <p class="texte-attenue">"Ancien logiciel, chèque conservé sans être encaissé. Votre nom et le motif restent au journal."</p>
                <ChampTexte id="cred-caution-montant".to_string() libelle="Montant reçu en euros".to_string() valeur=montant/>
                <ChampTexte id="cred-caution-motif".to_string() libelle="D'où vient-elle".to_string() valeur=motif/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| declarer())>"Déclarer reçue"</Bouton>
            </details>
            {c.declarations.into_iter().map(|d| view! {
                <LigneDeclaration declaration=d relu=relu ecriture=ecriture/>
            }).collect_view()}
        })}
    }
}

#[component]
fn FormulaireCredit(ecriture: Ecriture) -> impl IntoView {
    let foyer = RwSignal::new(String::new());
    let origine = RwSignal::new("caution".to_string());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let creer = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            invalide.set(Some("Choisissez le foyer.".into()));
            return;
        };
        let m = match montant_en_centimes(&montant.get_untracked()) {
            Ok(m) => m,
            Err(e) => {
                invalide.set(Some(e.to_string()));
                return;
            }
        };
        let (o, t) = (origine.get_untracked(), motif.get_untracked());
        if t.trim().is_empty() {
            invalide.set(Some("Un motif est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let c = session::client().credit_creer(f, &o, m, t.trim()).await?;
            Ok(format!(
                "Crédit n° {} de {} enregistré.",
                c.numero,
                euros(c.montant_centimes)
            ))
        });
    };
    let reprendre = move || {
        ecriture.lancer(async move {
            let r = session::client().credits_reprise().await?;
            Ok(format!(
                "{} crédit(s) repris (trop-perçus et avoirs non imputés).",
                r.crees.len()
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="rec-credit-form">
            <h2 id="rec-credit-form" class="vs-section-titre">"Crédits à restituer"</h2>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| reprendre())>"Reprendre les trop-perçus et les avoirs non imputés"</Bouton>
            <SelectionFoyer id="cred-foyer" valeur=foyer/>
            <Selection id="cred-origine".to_string() libelle="Origine".to_string() valeur=origine
                options=ORIGINES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
            {move || (origine.get() == "caution").then(|| view! { <CautionRecue foyer=foyer ecriture=ecriture/> })}
            <ChampTexte id="cred-montant".to_string() libelle="Montant en euros".to_string() valeur=montant requis=true/>
            <ChampTexte id="cred-motif".to_string() libelle="Motif".to_string() valeur=motif requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| creer())>"Enregistrer le crédit"</Bouton>
        </section>
    }
}

#[component]
fn CarteCredit(c: CreditDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let attend = c.attend_second_regard;
    let a_du_reste = c.reste_centimes > 0 && !attend;
    let valider = move || {
        ecriture.lancer(async move {
            let c = session::client().credit_valider(id).await?;
            Ok(format!("Crédit n° {} validé.", c.numero))
        });
    };
    let demander = move |mode: &'static str| {
        ecriture.lancer(async move {
            let r = session::client().remboursement_demander(id, mode).await?;
            Ok(format!("Remboursement n° {} demandé.", r.numero))
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Crédit {}", c.numero)>
            <p><strong>{format!("n° {} — {}", c.numero, c.foyer)}</strong>
                {format!(" — {} — {} sur {}", c.libelle_origine, euros(c.reste_centimes), euros(c.montant_centimes))}
                {c.dormant_depuis.map(|d| format!(" — dormant depuis le {}", d.format("%d/%m/%Y")))}</p>
            {c.motif.clone().map(|m| view! { <p class="texte-attenue">{m}</p> })}
            {attend.then(|| view! {
                <p>"Saisi à la main : une seconde personne le valide avant toute imputation ou remboursement."</p>
                <div class="rangee">
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| valider())>"Valider ce crédit (second regard)"</Bouton>
                </div>
            })}
            {(c.reste_centimes > 0 && c.dormant_depuis.is_none()).then(|| {
                let foyer = c.foyer_id;
                view! {
                    <details>
                        <summary>"Famille partie et injoignable ?"</summary>
                        <p class="texte-attenue">"Tous les crédits non rendus de cette famille sont marqués dormants à la date du jour : le délai de restitution court à partir de là. L'argent reste dû."</p>
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    let l = session::client().credits_dormants(foyer).await?;
                                    Ok(format!("{} crédit(s) marqué(s) dormant(s).", l.len()))
                                });
                            })>"Marquer dormants"</Bouton>
                    </details>
                }
            })}
            {c.remboursements.into_iter().map(|r| view! { <LigneRemboursement r=r ecriture=ecriture/> }).collect_view()}
            {a_du_reste.then(|| view! {
                <div class="rangee">
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| demander("virement"))>"Rembourser par virement (IBAN du mandat)"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| demander("cheque"))>"Rembourser par chèque"</Bouton>
                </div>
            })}
        </div>
    }
}

#[component]
fn LigneRemboursement(r: RemboursementDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let saisie = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let statut = r.statut.clone();
    let maintenant = chrono::Utc::now();
    let retenue = remise_retenue(&r, maintenant);
    let consigne = consigne_second_regard(&r, maintenant);
    let valider = move || {
        ecriture.lancer(async move {
            let r = session::client().remboursement_valider(id).await?;
            Ok(format!(
                "Validation enregistrée : {}.",
                libelle_statut(&r.statut)
            ))
        });
    };
    let remettre = move || {
        let s = saisie.get_untracked();
        if s.trim().is_empty() {
            invalide.set(Some(
                "Indiquez la référence du dépôt (portail bancaire, chèque).".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .remboursement_remettre(id, s.trim())
                .await?;
            Ok("Remboursement remis.".to_string())
        });
    };
    let executer = move || {
        let s = saisie.get_untracked();
        if !jour_valide(&s) {
            invalide.set(Some(
                "Indiquez la date de valeur constatée (AAAA-MM-JJ).".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .remboursement_executer(id, s.trim(), None)
                .await?;
            Ok("Exécution constatée (sans relevé).".to_string())
        });
    };
    let annuler = move || {
        let s = saisie.get_untracked();
        if s.trim().is_empty() {
            invalide.set(Some("Un motif est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .remboursement_annuler(id, s.trim())
                .await?;
            Ok("Remboursement annulé : le montant revient au crédit.".to_string())
        });
    };
    let motif_rejet = RwSignal::new(String::new());
    let rejeter = move || {
        let (jour, motif) = (saisie.get_untracked(), motif_rejet.get_untracked());
        if !jour_valide(&jour) || motif.trim().is_empty() {
            invalide.set(Some(
                "Indiquez la date du rejet (AAAA-MM-JJ) et le motif lu sur le relevé.".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .remboursement_rejeter(id, jour.trim(), motif.trim())
                .await?;
            Ok(
                "Rejet enregistré : le montant revient au crédit et la famille est prévenue."
                    .to_string(),
            )
        });
    };
    let apres_remise = matches!(statut.as_str(), "remis" | "execute");
    let a_valider = matches!(statut.as_str(), "a_valider" | "attente_seconde_validation")
        .then(|| libelle_valider(&statut));
    let avant_remise = matches!(
        statut.as_str(),
        "a_valider" | "attente_seconde_validation" | "valide"
    );
    view! {
        <div class="pile" role="group" aria-label=format!("Remboursement {}", r.numero)>
            <p>
                <Badge libelle=libelle_statut(&r.statut).to_string() ton=ton_statut(&r.statut)/>
                {format!(" Remboursement n° {} — {} — {}", r.numero, euros(r.montant_centimes), libelle_mode(&r.mode))}
                {r.iban_masque.clone().map(|m| format!(" ({m})"))}
                {r.titulaire_mandat.clone().map(|t| format!(", compte de {t}"))}
            </p>
            {consigne.map(|(titre, texte)| view! {
                <Alerte niveau=Niveau::Info titre=titre><p>{texte}</p></Alerte>
            })}
            {r.reference_remise.clone().map(|m| view! { <p class="texte-attenue">"Remis : "{m}</p> })}
            {r.execute_le.map(|d| view! { <p class="texte-attenue">{format!("Exécuté le {} ({})", d.format("%d/%m/%Y"), r.execute_mention.clone().unwrap_or_default())}</p> })}
            {r.motif_annulation.clone().map(|m| view! { <p class="texte-attenue">"Annulé : "{m}</p> })}
            {r.rejete_le.map(|d| view! { <p class="texte-attenue">{format!("Rejeté par la banque le {} : {}", d.format("%d/%m/%Y"), r.motif_rejet.clone().unwrap_or_default())}</p> })}
            {a_valider.map(|libelle| view! {
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| valider())>{libelle}</Bouton>
            })}
            {(avant_remise || apres_remise).then(|| view! {
                <ChampTexte id=format!("remb-saisie-{id}") libelle=if apres_remise { "Date lue sur le relevé (AAAA-MM-JJ)" } else { "Référence de remise ou motif d'annulation" }.to_string() valeur=saisie requis=false/>
                <div class="rangee">
                    {(statut == "valide").then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || retenue || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| remettre())>"Remettre (dépôt effectué)"</Bouton>
                    })}
                    {(statut == "remis").then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| executer())>"Constater l'exécution"</Bouton>
                    })}
                    {apres_remise.then(|| view! {
                        <ChampTexte id=format!("remb-rejet-{id}") libelle="Motif du rejet, s'il y en a un".to_string() valeur=motif_rejet requis=false/>
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| rejeter())>"Rejeté par la banque"</Bouton>
                    })}
                    {avant_remise.then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| annuler())>"Annuler"</Bouton>
                    })}
                </div>
            })}
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        </div>
    }
}
