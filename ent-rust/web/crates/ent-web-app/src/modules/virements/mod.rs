//! Comptes de remboursement saisis et lots de virements sortants (socle 25, lot P7b) : espace famille `/web/mes-ibans` (déclarer
//! un compte, le signer par passkey, demander un virement sur un compte signé) et comptabilité `/web/lots-remboursement`
//! (préparer un lot de virements validés, soumettre, valider en double validation, télécharger le fichier, remettre, annuler).
//! Le serveur décide (payeur seul, signature, deux personnes différentes) ; l'écran n'affiche jamais un IBAN complet.

mod modele;

use ent_types::paiements_virements::{IbanSaisiDto, LotRemboursementDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::comptabilite_factures::modele::nom_fichier_virement;
use crate::modules::finances::modele::lien_telechargement;
use crate::modules::recouvrement::{euros, le_jour};
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::webauthn;

use modele::{
    candidats_au_lot, iban_plausible, identifiants_coches, libelle_etat_lot, retenus, ton_etat_lot,
};

pub const ADRESSE_MES_IBANS: &str = "/web/mes-ibans";
pub const ADRESSE_LOTS_REMBOURSEMENT: &str = "/web/lots-remboursement";

fn echec_navigateur(m: String) -> ApiError {
    ApiError::Invalide(m)
}

#[component]
pub fn PageMesIbans() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mes_ibans().await }
    });
    let credits = LocalResource::new(move || {
        version.get();
        async { session::client().mes_credits().await }
    });
    // Portés par la page : la liste se recharge après chaque geste et recrée les cartes.
    let defis = RwSignal::new(Vec::<(
        Uuid,
        ent_types::paiements_virements::DefiSignatureDto,
    )>::new());
    let foyer = RwSignal::new(String::new());
    let iban = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let declarer = move || {
        let (f, i, t) = (
            foyer.get_untracked(),
            iban.get_untracked(),
            titulaire.get_untracked(),
        );
        let Ok(foyer_id) = Uuid::parse_str(f.trim()) else {
            invalide.set(Some("Choisissez le foyer du compte.".into()));
            return;
        };
        if !iban_plausible(&i) || t.trim().is_empty() {
            invalide.set(Some(
                "Indiquez un IBAN valide et le titulaire du compte.".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client()
                .iban_declarer(foyer_id, &i, None, t.trim())
                .await?;
            Ok(
                "Compte enregistré : signez-le avec votre passkey pour pouvoir l'utiliser."
                    .to_string(),
            )
        });
    };
    view! {
        <Title text="Mes comptes de remboursement"/>
        <EnTetePage titre="Mes comptes de remboursement"
            sous_titre="Vous seul(e), en tant que payeur, déclarez et signez le compte qui reçoit vos remboursements".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des comptes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun compte" message="Aucun compte de remboursement n'est déclaré. Ajoutez-en un ci-dessous."/> }.into_any(),
            Some(Ok(l)) => {
                let a_rembourser: Vec<(Uuid, Uuid, String)> = credits
                    .get()
                    .and_then(|r| r.ok())
                    .map(|c| c.into_iter().filter(|x| x.reste_centimes > 0).map(|x| (x.foyer_id, x.id, format!("{} — {}", euros(x.reste_centimes), x.libelle_origine))).collect())
                    .unwrap_or_default();
                l.into_iter().map(|i| {
                    // Un compte ne reçoit que les crédits de son foyer.
                    let siens: Vec<(Uuid, String)> = a_rembourser.iter().filter(|c| c.0 == i.foyer_id).map(|c| (c.1, c.2.clone())).collect();
                    view! { <CarteIban iban=i credits=siens ecriture=ecriture defis=defis/> }
                }).collect_view().into_any()
            }
        }}
        <section class="pile carte" aria-labelledby="iban-nouveau">
            <h2 id="iban-nouveau" class="vs-section-titre">"Nouveau compte"</h2>
            <p>"Votre IBAN est chiffré et ne s'affiche plus jamais en entier. Il doit être celui de votre foyer ; la signature se fait avec votre passkey."</p>
            {move || {
                let mut options = vec![(String::new(), "— Choisir le foyer —".to_string())];
                for c in credits.get().and_then(|r| r.ok()).unwrap_or_default() {
                    let v = c.foyer_id.to_string();
                    if !options.iter().any(|(o, _)| *o == v) {
                        options.push((v, c.foyer));
                    }
                }
                view! { <Selection id="iban-foyer".to_string() libelle="Foyer".to_string() valeur=foyer options=options requis=true/> }
            }}
            <ChampTexte id="iban-iban".to_string() libelle="IBAN".to_string() valeur=iban requis=true/>
            <ChampTexte id="iban-titulaire".to_string() libelle="Titulaire du compte".to_string() valeur=titulaire requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| declarer())>"Enregistrer le compte"</Bouton>
        </section>
    }
}

#[component]
fn CarteIban(
    iban: IbanSaisiDto,
    credits: Vec<(Uuid, String)>,
    ecriture: Ecriture,
    defis: RwSignal<Vec<(Uuid, ent_types::paiements_virements::DefiSignatureDto)>>,
) -> impl IntoView {
    let id = iban.id;
    // Deux gestes : lire l'autorisation exacte (texte et intention), puis signer ce texte avec la passkey.
    let defi = Signal::derive(move || {
        defis
            .get()
            .into_iter()
            .find(|(i, _)| *i == id)
            .map(|(_, d)| d)
    });
    let lire = move || {
        ecriture.lancer(async move {
            let d = session::client().iban_defi(id).await?;
            defis.update(|v| {
                v.retain(|(i, _)| *i != id);
                v.push((id, d));
            });
            Ok("Lisez l'autorisation ci-dessous, puis signez-la.".to_string())
        });
    };
    let signer = move || {
        let Some(d) = defi.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let client = session::client();
            let assertion = webauthn::signer_defi(&d.options)
                .await
                .map_err(echec_navigateur)?;
            client.iban_signer(id, d.defi_id, assertion).await?;
            defis.update(|v| v.retain(|(i, _)| *i != id));
            Ok("Compte signé.".to_string())
        });
    };
    let rembourser = move |credit: Uuid| {
        ecriture.lancer(async move {
            session::client()
                .mon_credit_rembourser_iban(credit, id)
                .await?;
            Ok("Votre demande de virement est enregistrée.".to_string())
        });
    };
    // Retirer est définitif : un second appui le confirme.
    let confirmer = RwSignal::new(false);
    let retirer = move || {
        if !confirmer.get_untracked() {
            confirmer.set(true);
            return;
        }
        ecriture.lancer(async move {
            session::client().iban_retirer(id).await?;
            Ok("Compte retiré : plus aucun remboursement n'y sera versé.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-label=format!("Compte {}", iban.iban_masque)>
            <h2 class="vs-section-titre">{iban.iban_masque.clone()}</h2>
            <p>{iban.titulaire.clone()}" — "<Badge libelle=if iban.signe { "Signé" } else { "À signer" }.to_string()
                ton=if iban.signe { ent_web_ui::TonEtat::Ok } else { ent_web_ui::TonEtat::Avertissement }/></p>
            {(!iban.signe).then(|| view! {
                {move || match defi.get() {
                    None => view! {
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| lire())>"Lire l'autorisation à signer"</Bouton>
                    }.into_any(),
                    Some(d) => view! {
                        <blockquote class="pile">
                            <p>{d.texte.clone()}</p>
                            <p><strong>{d.intention.clone()}</strong></p>
                        </blockquote>
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| signer())>"Signer avec ma passkey"</Bouton>
                    }.into_any(),
                }}
            })}
            {iban.signe.then(|| credits.into_iter().map(|(c, libelle)| view! {
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| rembourser(c))>{format!("Me rembourser {libelle} sur ce compte")}</Bouton>
            }).collect_view())}
            {move || confirmer.get().then(|| view! {
                <p>"Un remboursement déjà demandé sur ce compte ne partira plus : vous devrez en demander un nouveau."</p>
            })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| retirer())>
                {move || if confirmer.get() { "Confirmer le retrait" } else { "Retirer ce compte" }}
            </Bouton>
        </section>
    }
}

#[component]
pub fn PageLotsRemboursement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let lots = LocalResource::new(move || {
        version.get();
        async { session::client().lots_remboursement().await }
    });
    let credits = LocalResource::new(move || {
        version.get();
        async { session::client().credits_registre().await }
    });
    // Portés par la page : la liste se recharge après chaque geste et recrée les cartes.
    let liens = RwSignal::new(Vec::<(Uuid, String, String)>::new());
    let coches = RwSignal::new(Vec::<Uuid>::new());
    let date = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let preparer = move || {
        let Ok(d) = chrono::NaiveDate::parse_from_str(date.get_untracked().trim(), "%Y-%m-%d")
        else {
            invalide.set(Some("Indiquez la date d'exécution (un jour ouvré).".into()));
            return;
        };
        let ids = credits
            .get()
            .and_then(|r| r.ok())
            .map(|c| {
                let tous: Vec<_> = c.into_iter().flat_map(|x| x.remboursements).collect();
                let cand = candidats_au_lot(&tous, chrono::Utc::now());
                identifiants_coches(&cand, &coches.get_untracked())
            })
            .unwrap_or_default();
        if ids.is_empty() {
            invalide.set(Some(
                "Cochez au moins un remboursement par virement validé.".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let l = session::client()
                .lot_remboursement_preparer(&ids, d)
                .await?;
            Ok(format!(
                "Lot {} préparé : {} virement(s), {}.",
                l.numero,
                l.nb_paiements,
                euros(l.total_centimes)
            ))
        });
    };
    view! {
        <Title text="Lots de virements de remboursement"/>
        <EnTetePage titre="Lots de virements de remboursement"
            sous_titre="Regrouper les remboursements validés en un fichier de virements, à double validation".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match credits.get() {
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Ok(c)) => {
                let tous: Vec<_> = c.into_iter().flat_map(|x| x.remboursements).collect();
                let maintenant = chrono::Utc::now();
                let cand: Vec<_> = candidats_au_lot(&tous, maintenant).into_iter().cloned().collect();
                let attente = retenus(&tous, maintenant)
                    .into_iter()
                    .filter_map(|r| r.remise_possible_le.map(|le| (r.numero, r.montant_centimes, le)))
                    .collect::<Vec<_>>();
                view! {
                    <section class="pile carte" aria-labelledby="lot-nouveau">
                        <h2 id="lot-nouveau" class="vs-section-titre">"Préparer un lot"</h2>
                        {if cand.is_empty() {
                            view! { <p class="texte-attenue">"Aucun remboursement par virement validé n'attend un lot."</p> }.into_any()
                        } else {
                            cand.into_iter().map(|r| {
                                let rid = r.id;
                                view! {
                                    <label class="rangee">
                                        <input type="checkbox" on:change=move |ev| {
                                            let coche = event_target_checked(&ev);
                                            coches.update(|v| { v.retain(|x| *x != rid); if coche { v.push(rid); } });
                                        }/>
                                        {format!("N° {} — {} — {}", r.numero, euros(r.montant_centimes), r.iban_masque.clone().unwrap_or_default())}
                                    </label>
                                }
                            }).collect_view().into_any()
                        }}
                        {(!attente.is_empty()).then(|| view! {
                            <p class="texte-attenue">"Comptes bancaires récents : ces virements entrent dans un lot 48 heures après leur première validation."</p>
                            <ul>{attente.into_iter().map(|(n, m, le)| view! {
                                <li>{format!("N° {n} — {} — possible {}", euros(m), le_jour(le))}</li>
                            }).collect_view()}</ul>
                        })}
                        <ChampTexte id="lot-date".to_string() libelle="Date d'exécution".to_string() valeur=date genre="date" requis=true/>
                        {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| preparer())>"Préparer le lot"</Bouton>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
        {move || match lots.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des lots…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun lot" message="Aucun lot de virements n'a encore été préparé."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|lot| view! { <CarteLot lot=lot ecriture=ecriture liens=liens/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn CarteLot(
    lot: LotRemboursementDto,
    ecriture: Ecriture,
    liens: RwSignal<Vec<(Uuid, String, String)>>,
) -> impl IntoView {
    let id = lot.id;
    let mdp = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let non_depose = RwSignal::new(false);
    let geste = move |nom: &'static str, message: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .lot_remboursement_geste(id, nom, None)
                .await?;
            Ok(message.to_string())
        });
    };
    // Le fichier produit a pu partir à la banque : l'annulation demande un motif et la déclaration « non déposé » (PA-07).
    let annuler = move || {
        let m = motif.get_untracked();
        let nd = non_depose.get_untracked();
        ecriture.lancer(async move {
            if m.trim().is_empty() {
                return Err(ApiError::Invalide(
                    "Indiquez le motif de l'annulation.".to_string(),
                ));
            }
            session::client()
                .lot_remboursement_annuler(id, &m, nd)
                .await?;
            Ok("Lot annulé.".to_string())
        });
    };
    let valider = move || {
        let m = mdp.get_untracked();
        ecriture.lancer(async move {
            session::client().lot_remboursement_valider(id, &m).await?;
            Ok("Validation enregistrée.".to_string())
        });
    };
    let lien_fichier = Signal::derive(move || {
        liens
            .get()
            .into_iter()
            .find(|(i, _, _)| *i == id)
            .map(|(_, l, n)| (l, n))
    });
    let fichier = move || {
        ecriture.lancer(async move {
            let f = session::client().lot_remboursement_fichier(id).await?;
            let lien = lien_telechargement(&f.contenu, "application/xml");
            let nom = nom_fichier_virement(&f);
            liens.update(|v| {
                v.retain(|(i, _, _)| *i != id);
                v.push((id, lien, nom));
            });
            Ok(format!(
                "Fichier {} généré (empreinte {}…).",
                f.nom,
                f.sha256.chars().take(12).collect::<String>()
            ))
        });
    };
    let etat = lot.etat.clone();
    let etat_genere = etat == "genere";
    view! {
        <section class="pile carte" aria-label=format!("Lot {}", lot.numero)>
            <h2 class="vs-section-titre">{format!("Lot {}", lot.numero)}</h2>
            <p><Badge libelle=libelle_etat_lot(&lot.etat).to_string() ton=ton_etat_lot(&lot.etat)/>
                {format!(" — {} virement(s), {}, exécution le {}", lot.nb_paiements, euros(lot.total_centimes), lot.date_execution.format("%d/%m/%Y"))}
                {lot.double_validation.then_some(" — double validation")}</p>
            <div class="rangee">
                {(etat == "brouillon").then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("soumission", "Lot soumis à validation."))>"Soumettre à validation"</Bouton>
                })}
                {(etat == "valide" || etat == "genere").then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| fichier())>"Générer ou relire le fichier"</Bouton>
                })}
                {(etat == "genere").then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| geste("remise", "Lot remis à la banque."))>"Marquer comme remis à la banque"</Bouton>
                })}
                {(etat != "remis" && etat != "annule").then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get() || (etat_genere && !non_depose.get()))
                        on_click=Callback::new(move |_| annuler())>"Annuler le lot"</Bouton>
                })}
            </div>
            {(etat != "remis" && etat != "annule").then(|| view! {
                <ChampTexte id=format!("lot-motif-{id}") libelle="Motif de l'annulation (obligatoire)".to_string() valeur=motif requis=true/>
            })}
            {move || lien_fichier.get().map(|(lien, nom)| view! {
                <p><a href=lien download=nom>"Enregistrer le fichier de virement (à déposer à la banque)"</a></p>
            })}
            {etat_genere.then(|| view! {
                <Case id=format!("lot-nondepose-{id}") libelle="Je confirme que le fichier n'a jamais été déposé à la banque (sinon, marquer le lot comme remis)" coche=non_depose/>
            })}
            {(etat == "a_valider").then(|| view! {
                <ChampTexte id=format!("lot-mdp-{id}") libelle="Votre mot de passe (validation)".to_string() valeur=mdp genre="password" requis=true autocomplete="current-password"/>
                <ConfirmerParPasskey champ=mdp/>
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| valider())>"Valider le lot"</Bouton>
            })}
        </section>
    }
}
