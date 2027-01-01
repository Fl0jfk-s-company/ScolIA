//! Trésorerie (socle 48, lot CG7b) : `/web/comptabilite/tresorerie`. Comptes bancaires, import de relevés, rapprochement (automatique
//! puis à la main), état de rapprochement mensuel signé, caisses (opérations, plafond, comptages vérifiés) et prévisionnel.
//! L'écran n'ajoute aucune règle : droits `tresorerie.*`, somme des lignes = montant, signature à écart nul par une autre personne,
//! vérification d'un comptage par un autre que son auteur sont ceux du serveur. **Aucun identifiant bancaire d'utilisateur** : seul un
//! fichier de relevé est importé ; **aucun IBAN complet affiché**.

mod modele;

use ent_types::comptabilite::{CompteBancaireDto, MouvementBancaireDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::internat::confirme::BoutonConfirme;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::*;

#[component]
pub fn PageTresorerie() -> impl IntoView {
    let section = RwSignal::new("banque".to_string());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let options = vec![
        OptionSegment::new("banque", "Banque et rapprochement"),
        OptionSegment::new("etats", "États mensuels"),
        OptionSegment::new("caisse", "Caisses"),
        OptionSegment::new("previsionnel", "Prévisionnel"),
    ];
    let compte = RwSignal::new(String::new());
    let comptes = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().tre_comptes().await }
    });
    view! {
        <Title text="Trésorerie"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Trésorerie".to_string()
            sous_titre="Relevés bancaires, rapprochement, caisses et prévisionnel. Aucun identifiant bancaire n'est demandé : on importe un fichier de relevé.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Segmente nom="tre-section" legende="Section" options=options valeur=section/>
        {move || match section.get().as_str() {
            "etats" => view! { <Etats comptes=comptes compte=compte version=version ecriture=ecriture/> }.into_any(),
            "caisse" => view! { <Caisses version=version ecriture=ecriture/> }.into_any(),
            "previsionnel" => view! { <Previsionnel version=version ecriture=ecriture/> }.into_any(),
            _ => view! { <Banque comptes=comptes compte=compte version=version ecriture=ecriture/> }.into_any(),
        }}
    }
}

/// Sélecteur de compte bancaire commun à « Banque » et « États mensuels ».
#[component]
fn ChoixCompte(
    comptes: LocalResource<Result<Vec<CompteBancaireDto>, ApiError>>,
    compte: RwSignal<String>,
) -> impl IntoView {
    Effect::new(move |_| {
        if let Some(Ok(l)) = comptes.get() {
            let courant = compte.get_untracked();
            if !l.iter().any(|c| c.id.to_string() == courant) {
                compte.set(
                    l.iter()
                        .find(|c| c.actif)
                        .map(|c| c.id.to_string())
                        .unwrap_or_default(),
                );
            }
        }
    });
    view! {
        {move || match comptes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des comptes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun compte bancaire" message="Déclarez un compte pour importer ses relevés."/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = l.iter().map(|c| (c.id.to_string(), phrase_compte(c))).collect();
                view! { <Selection id="tre-compte" libelle="Compte bancaire" valeur=compte options=options/> }.into_any()
            }
        }}
    }
}

fn compte_choisi(compte: RwSignal<String>) -> Option<Uuid> {
    Uuid::parse_str(&compte.get()).ok()
}

// ───────────────────────── banque ─────────────────────────

#[component]
fn Banque(
    comptes: LocalResource<Result<Vec<CompteBancaireDto>, ApiError>>,
    compte: RwSignal<String>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        {move || moteur.get().a("tresorerie.gerer").then(|| view! { <NouveauCompte ecriture=ecriture/> })}
        <section aria-labelledby="tre-b">
            <h2 id="tre-b" class="vs-section-titre">"Compte bancaire"</h2>
            <ChoixCompte comptes=comptes compte=compte/>
            {move || compte_choisi(compte).map(|id| view! { <DetailCompte id=id version=version ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn NouveauCompte(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let numero = RwSignal::new("512000".to_string());
    let iban = RwSignal::new(String::new());
    let bic = RwSignal::new(String::new());
    let depart = RwSignal::new(String::new());
    let solde = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="tre-nc">
            <h2 id="tre-nc" class="vs-section-titre">"Déclarer un compte bancaire"</h2>
            <details>
                <summary>"Nouveau compte"</summary>
                <p class="texte-attenue">"L'IBAN n'est jamais conservé en clair : seul un masque s'affiche ensuite. Le solde de départ est celui de la banque au début du suivi."</p>
                <ChampTexte id="tre-nc-libelle" libelle="Libellé" valeur=libelle/>
                <ChampTexte id="tre-nc-numero" libelle="Compte comptable (512…)" valeur=numero/>
                <ChampTexte id="tre-nc-iban" libelle="IBAN" valeur=iban autocomplete="off"/>
                <ChampTexte id="tre-nc-bic" libelle="BIC (facultatif)" valeur=bic/>
                <ChampTexte id="tre-nc-depart" libelle="Début du suivi" valeur=depart genre="date"/>
                <ChampTexte id="tre-nc-solde" libelle="Solde de la banque à cette date (€)" valeur=solde inputmode="decimal"/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_compte(&libelle.get_untracked(), &numero.get_untracked(), &iban.get_untracked(), &bic.get_untracked(), &depart.get_untracked(), &solde.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(b) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                let c = session::client().tre_creer_compte(&b).await?;
                                iban.try_set(String::new());
                                Ok(format!("Compte {} déclaré.", c.iban_masque))
                            })
                        }
                    }
                })>"Déclarer le compte"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn DetailCompte(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let etat = RwSignal::new("a_rapprocher".to_string());
    let bilan = RwSignal::new(None::<String>);
    let mouvements = LocalResource::new(move || {
        let _ = version.get();
        let e = etat.get();
        async move { session::client().tre_mouvements(id, Some(e.as_str())).await }
    });
    let etats = vec![
        ("a_rapprocher".to_string(), "À rapprocher".to_string()),
        ("rapproche".to_string(), "Rapprochés".to_string()),
        ("ignore".to_string(), "Ignorés".to_string()),
        (String::new(), "Tous".to_string()),
    ];
    view! {
        {move || moteur.get().a("tresorerie.gerer").then(|| view! { <ImportReleve id=id ecriture=ecriture/> })}
        {move || moteur.get().a("tresorerie.gerer").then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let r = session::client().tre_rapprocher_auto(id).await?;
                    let p = phrase_auto(&r);
                    bilan.set(Some(p.clone()));
                    Ok(p)
                })
            })>"Rapprocher automatiquement"</Bouton>
        })}
        {move || bilan.get().map(|b| view! { <p role="status">{b}</p> })}
        {move || moteur.get().a("tresorerie.gerer").then(|| view! {
            <details>
                <summary>"Désactiver ce compte"</summary>
                <p class="texte-attenue">"Un compte désactivé ne reçoit plus de relevé. Son historique reste consultable."</p>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let c = session::client().tre_desactiver_compte(id).await?;
                        Ok(format!("Compte {} désactivé.", c.iban_masque))
                    })
                })>"Confirmer la désactivation"</Bouton>
            </details>
        })}
        <h3>"Mouvements du relevé"</h3>
        <Selection id="tre-m-etat" libelle="État" valeur=etat options=etats/>
        {move || match mouvements.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des mouvements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mouvements.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun mouvement" message="Importez un relevé, ou changez le filtre."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste">
                    {l.into_iter().map(|m| view! { <Mouvement m=m compte=id ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn ImportReleve(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let format = RwSignal::new("camt053".to_string());
    let contenu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = FORMATS_RELEVE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <details>
            <summary>"Importer un relevé"</summary>
            <p class="texte-attenue">"Collez le contenu du fichier de relevé téléchargé sur le site de la banque. Importer deux fois le même relevé ne change rien."</p>
            <Selection id="tre-i-format" libelle="Format" valeur=format options=options/>
            <ZoneTexte id="tre-i-contenu" libelle="Contenu du fichier" valeur=contenu/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_releve(&format.get_untracked(), &contenu.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().tre_importer_releve(id, &b).await?;
                            // Vidé seulement après succès : un refus ne fait pas recoller le relevé.
                            contenu.try_set(String::new());
                            Ok(phrase_releve(&r))
                        })
                    }
                }
            })>"Importer"</Bouton>
        </details>
    }
}

#[component]
fn Mouvement(m: MouvementBancaireDto, compte: Uuid, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = m.id;
    let montant = m.montant_centimes;
    let texte = phrase_mouvement(&m);
    let a_rapprocher = m.etat == "a_rapprocher";
    let rapproche = m.etat == "rapproche";
    let ignore = m.etat == "ignore";
    let ouvert = RwSignal::new(false);
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <div class="ach-actions">
                {move || (a_rapprocher && moteur.get().a("tresorerie.gerer")).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Rapprocher à la main"</Bouton>
                    <MotifAction id=format!("tre-ign-{id}") libelle="Ignorer" ecriture=ecriture on_valider=Callback::new(move |motif: String| {
                        ecriture.lancer(async move {
                            session::client().tre_decider_mouvement(id, "ignorer", &motif).await?;
                            Ok("Mouvement ignoré.".to_string())
                        })
                    })/>
                })}
                {move || (rapproche && moteur.get().a("tresorerie.gerer")).then(|| view! {
                    <MotifAction id=format!("tre-def-{id}") libelle="Défaire le rapprochement" ecriture=ecriture on_valider=Callback::new(move |motif: String| {
                        ecriture.lancer(async move {
                            session::client().tre_decider_mouvement(id, "defaire", &motif).await?;
                            Ok("Rapprochement défait.".to_string())
                        })
                    })/>
                })}
                {move || (ignore && moteur.get().a("tresorerie.gerer")).then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().tre_rouvrir_mouvement(id).await?;
                            Ok("Mouvement rouvert.".to_string())
                        })
                    })>"Rouvrir"</Bouton>
                })}
            </div>
            {move || ouvert.get().then(|| view! { <Candidats mouvement=id montant=montant compte=compte ecriture=ecriture/> })}
        </li>
    }
}

#[component]
fn Candidats(mouvement: Uuid, montant: i64, compte: Uuid, ecriture: Ecriture) -> impl IntoView {
    let candidats =
        LocalResource::new(move || async move { session::client().tre_candidats(mouvement).await });
    let autres =
        LocalResource::new(
            move || async move { session::client().tre_lignes_a_pointer(compte).await },
        );
    let cochees = RwSignal::new(Vec::<Uuid>::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <div class="ach-lignes">
            <p class="texte-attenue">"Cochez les lignes d'écriture du compte bancaire qui correspondent ; leur total doit égaler le mouvement."</p>
            {move || match candidats.get() {
                None => view! { <Squelette lignes=2 libelle="Recherche des candidats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| candidats.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let reste = autres.get().and_then(Result::ok).unwrap_or_default();
                    let ids: Vec<Uuid> = l.iter().map(|x| x.ligne_id).collect();
                    let mut toutes = l;
                    toutes.extend(reste.into_iter().filter(|x| !ids.contains(&x.ligne_id)));
                    let toutes = StoredValue::new(toutes);
                    view! {
                        {if toutes.get_value().is_empty() {
                            view! { <p class="texte-attenue">"Aucune ligne d'écriture en attente de pointage."</p> }.into_any()
                        } else {
                            view! {
                                <ul class="voy-liste voy-liste--simple">
                                    {toutes.get_value().into_iter().map(|l| {
                                        let lid = l.ligne_id;
                                        let coche = RwSignal::new(false);
                                        Effect::new(move |_| {
                                            let c = coche.get();
                                            cochees.update(|v| {
                                                v.retain(|x| *x != lid);
                                                if c { v.push(lid); }
                                            });
                                        });
                                        view! { <li><Case id=format!("tre-c-{mouvement}-{lid}") libelle=phrase_ligne_banque(&l) coche=coche/></li> }
                                    }).collect_view()}
                                </ul>
                                <p aria-live="polite">{move || phrase_somme(montant, &toutes.get_value(), &cochees.get())}</p>
                            }.into_any()
                        }}
                    }.into_any()
                }
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_rapprochement(&cochees.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().tre_rapprocher(mouvement, &b).await?;
                            Ok("Mouvement rapproché.".to_string())
                        })
                    }
                }
            })>"Rapprocher"</Bouton>
        </div>
    }
}

/// Action qui demande un motif (ignorer, défaire, annuler…).
#[component]
fn MotifAction(
    #[prop(into)] id: String,
    libelle: &'static str,
    ecriture: Ecriture,
    on_valider: Callback<String>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>{libelle}</summary>
            <ChampTexte id=format!("{id}-motif") libelle="Motif (3 caractères au moins)" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_motif(&motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(m) => {
                        erreur.set(None);
                        motif.set(String::new());
                        on_valider.run(m);
                    }
                }
            })>{libelle}</Bouton>
        </details>
    }
}

// ───────────────────────── états mensuels ─────────────────────────

#[component]
fn Etats(
    comptes: LocalResource<Result<Vec<CompteBancaireDto>, ApiError>>,
    compte: RwSignal<String>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <section aria-labelledby="tre-e">
            <h2 id="tre-e" class="vs-section-titre">"États de rapprochement mensuels"</h2>
            <p class="texte-attenue">"Pièce de clôture : soldes, éléments en attente de part et d'autre, écart inexpliqué. Un état ne se signe qu'à écart nul, par une autre personne que celle qui l'a préparé."</p>
            <ChoixCompte comptes=comptes compte=compte/>
            {move || compte_choisi(compte).map(|id| {
                let mois = RwSignal::new(String::new());
                let erreur = RwSignal::new(None::<String>);
                let liste = LocalResource::new(move || {
                    let _ = version.get();
                    async move { session::client().tre_etats(id).await }
                });
                view! {
                    {move || moteur.get().a("tresorerie.gerer").then(|| view! {
                        <ChampTexte id="tre-e-mois" libelle="Mois à préparer" valeur=mois genre="month"/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            match composer_etat(&mois.get_untracked()) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(b) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        let e = session::client().tre_preparer_etat(id, &b).await?;
                                        Ok(format!("État préparé : écart inexpliqué {}.", crate::modules::finances::modele::euros(e.ecart_inexplique_centimes)))
                                    })
                                }
                            }
                        })>"Préparer l'état"</Bouton>
                    })}
                    {move || match liste.get() {
                        None => view! { <Squelette lignes=2 libelle="Chargement des états…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                        Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun état" message="Préparez l'état d'un mois."/> }.into_any(),
                        Some(Ok(l)) => view! {
                            <ul class="voy-liste">
                                {l.into_iter().map(|e| {
                                    let eid = e.id;
                                    let texte = phrase_etat(&e);
                                    let signable = peut_signer(&e);
                                    let prepare = e.etat == "prepare";
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{texte}</span>
                                            {(prepare && !signable).then(|| view! { <span role="status">"Écart inexpliqué : pointez les éléments avant de signer."</span> })}
                                            {move || (signable && moteur.get().a("tresorerie.signer")).then(|| view! {
                                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().tre_signer_etat(eid).await?;
                                                        Ok("État signé.".to_string())
                                                    })
                                                })>"Signer l'état"</Bouton>
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any(),
                    }}
                }
            })}
        </section>
    }
}

// ───────────────────────── caisses ─────────────────────────

#[component]
fn Caisses(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().tre_caisses().await }
    });
    view! {
        {move || moteur.get().a("tresorerie.gerer").then(|| view! { <NouvelleCaisse ecriture=ecriture/> })}
        <section aria-labelledby="tre-c">
            <h2 id="tre-c" class="vs-section-titre">"Caisses"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des caisses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune caisse" message="Créez une caisse (compte 53…) avec son plafond."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <Caisse c=c version=version ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn NouvelleCaisse(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let numero = RwSignal::new("530000".to_string());
    let plafond = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Créer une caisse"</summary>
            <ChampTexte id="tre-nca-libelle" libelle="Libellé" valeur=libelle/>
            <ChampTexte id="tre-nca-numero" libelle="Compte comptable (53…)" valeur=numero/>
            <ChampTexte id="tre-nca-plafond" libelle="Plafond (€)" valeur=plafond inputmode="decimal"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_caisse(&libelle.get_untracked(), &numero.get_untracked(), &plafond.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().tre_creer_caisse(&b).await?;
                            Ok("Caisse créée.".to_string())
                        })
                    }
                }
            })>"Créer la caisse"</Bouton>
        </details>
    }
}

#[component]
fn Caisse(
    c: ent_types::comptabilite::CaisseDto,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = c.id;
    let theorique = c.solde_theorique_centimes;
    let texte = phrase_caisse(&c);
    let plafond = c.au_dessus_du_plafond;
    let actif = c.actif;
    let operations = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().tre_operations(id).await }
    });
    let comptages = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().tre_comptages(id).await }
    });
    view! {
        <h3>{c.libelle.clone()}</h3>
        {if plafond {
            view! { <Alerte niveau=Niveau::Avertissement titre="Plafond dépassé">{texte}</Alerte> }.into_any()
        } else {
            view! { <p>{texte}</p> }.into_any()
        }}
        <h4>"Opérations"</h4>
        {move || match operations.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des opérations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| operations.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune opération."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|o| {
                        let oid = o.id;
                        let annulable = !o.annulee;
                        let t = phrase_operation(&o);
                        view! {
                            <li class="voy-ligne">
                                <span>{t}</span>
                                {move || (annulable && moteur.get().a("tresorerie.gerer")).then(|| view! {
                                    <MotifAction id=format!("tre-ann-{oid}") libelle="Annuler l'opération" ecriture=ecriture on_valider=Callback::new(move |m: String| {
                                        ecriture.lancer(async move {
                                            session::client().tre_annuler_operation(oid, &m).await?;
                                            Ok("Opération annulée.".to_string())
                                        })
                                    })/>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || moteur.get().a("tresorerie.gerer").then(|| view! { <NouvelleOperation caisse=id ecriture=ecriture/> })}
        <h4>"Comptages"</h4>
        {move || match comptages.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des comptages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptages.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun comptage."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|k| {
                        let kid = k.id;
                        let a_verifier = k.verifie_par.is_none();
                        let t = phrase_comptage(&k);
                        view! {
                            <li class="voy-ligne">
                                <span>{t}</span>
                                {move || (a_verifier && moteur.get().a("tresorerie.signer")).then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().tre_verifier_comptage(kid).await?;
                                            Ok("Comptage vérifié.".to_string())
                                        })
                                    })>"Vérifier le comptage"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || moteur.get().a("tresorerie.gerer").then(|| view! { <NouveauComptage caisse=id theorique=theorique ecriture=ecriture/> })}
        {move || (actif && moteur.get().a("tresorerie.gerer")).then(|| view! {
            <details>
                <summary>"Clôturer la caisse"</summary>
                <p class="texte-attenue">"Le solde doit être nul (versez-le en banque par une sortie) et le dernier comptage vérifié par une autre personne."</p>
                <BoutonConfirme id=format!("tre-clore-{id}") libelle="Clôturer la caisse" titre="Clôturer cette caisse ?"
                    message="Elle n'acceptera plus aucune opération et ne se rouvre pas. Son historique reste lisible."
                    desactive=ecriture.en_cours
                    on_confirmer=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().tre_cloturer_caisse(id).await?;
                            Ok("Caisse clôturée.".to_string())
                        })
                    })/>
            </details>
        })}
        {(!actif).then(|| view! { <p class="texte-attenue">"Caisse clôturée : plus aucune opération."</p> })}
    }
}

#[component]
fn NouvelleOperation(caisse: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour_op = RwSignal::new(
        crate::noyau::temps::aujourdhui()
            .format("%Y-%m-%d")
            .to_string(),
    );
    let sens = RwSignal::new("entree".to_string());
    let montant = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let sens_options = vec![
        ("entree".to_string(), "Entrée".to_string()),
        ("sortie".to_string(), "Sortie".to_string()),
    ];
    view! {
        <details>
            <summary>"Enregistrer une opération"</summary>
            <ChampTexte id=format!("tre-op-date-{caisse}") libelle="Date" valeur=jour_op genre="date"/>
            <Selection id=format!("tre-op-sens-{caisse}") libelle="Sens" valeur=sens options=sens_options/>
            <ChampTexte id=format!("tre-op-montant-{caisse}") libelle="Montant (€)" valeur=montant inputmode="decimal"/>
            <ChampTexte id=format!("tre-op-libelle-{caisse}") libelle="Libellé" valeur=libelle/>
            <ChampTexte id=format!("tre-op-piece-{caisse}") libelle="Référence de la pièce (facultatif)" valeur=piece/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_operation(&jour_op.get_untracked(), &sens.get_untracked(), &montant.get_untracked(), &libelle.get_untracked(), &piece.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().tre_operation(caisse, &b).await?;
                            Ok("Opération enregistrée.".to_string())
                        })
                    }
                }
            })>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn NouveauComptage(caisse: Uuid, theorique: i64, ecriture: Ecriture) -> impl IntoView {
    let jour_c = RwSignal::new(
        crate::noyau::temps::aujourdhui()
            .format("%Y-%m-%d")
            .to_string(),
    );
    let compte = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Enregistrer un comptage"</summary>
            <p class="texte-attenue">"Comptez la caisse sans regarder le théorique. Un écart se motive ; une autre personne vérifie ensuite le comptage."</p>
            <ChampTexte id=format!("tre-ct-date-{caisse}") libelle="Date du comptage" valeur=jour_c genre="date"/>
            <ChampTexte id=format!("tre-ct-montant-{caisse}") libelle="Montant compté (€)" valeur=compte inputmode="decimal"/>
            <ChampTexte id=format!("tre-ct-motif-{caisse}") libelle="Motif de l'écart (si le compté diffère)" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_comptage(&jour_c.get_untracked(), &compte.get_untracked(), &motif.get_untracked(), theorique) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().tre_comptage(caisse, &b).await?;
                            Ok("Comptage enregistré : à faire vérifier par une autre personne.".to_string())
                        })
                    }
                }
            })>"Enregistrer le comptage"</Bouton>
        </details>
    }
}

// ───────────────────────── prévisionnel ─────────────────────────

#[component]
fn Previsionnel(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let semaines = RwSignal::new("13".to_string());
    let prev = LocalResource::new(move || {
        let _ = version.get();
        let n = semaines
            .get()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=52).contains(n));
        async move { session::client().tre_previsionnel(n).await }
    });
    let manuelles = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().tre_previsions().await }
    });
    view! {
        <section aria-labelledby="tre-p">
            <h2 id="tre-p" class="vs-section-titre">"Prévisionnel de trésorerie"</h2>
            <p class="texte-attenue">"À partir du solde comptable des comptes bancaires : échéances clients et fournisseurs non lettrées, plus vos prévisions (paie, subventions, impôts, emprunts)."</p>
            <ChampTexte id="tre-p-semaines" libelle="Nombre de semaines (1 à 52)" valeur=semaines inputmode="numeric"/>
            {move || match prev.get() {
                None => view! { <Squelette lignes=3 libelle="Calcul du prévisionnel…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| prev.refetch())/> }.into_any(),
                Some(Ok(p)) => view! {
                    {alerte_previsionnel(&p).map(|a| view! { <Alerte niveau=Niveau::Avertissement titre="Trésorerie">{a}</Alerte> })}
                    <p>{format!("Solde de départ : {}", crate::modules::finances::modele::euros(p.solde_depart_centimes))}</p>
                    <ul class="voy-liste voy-liste--simple">
                        {p.semaines.iter().map(|s| view! { <li class="voy-ligne">{phrase_semaine(s)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Prévisions saisies"</h3>
            {move || match manuelles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des prévisions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| manuelles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune prévision saisie."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| {
                            let pid = p.id;
                            let t = format!("{} · {} · {} · {}", jour(p.date_prevue), libelle_nature_prevision(&p.nature), crate::modules::finances::modele::euros(p.montant_centimes), p.libelle);
                            view! {
                                <li class="voy-ligne">
                                    <span>{t}</span>
                                    {move || moteur.get().a("tresorerie.gerer").then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().tre_retirer_prevision(pid).await?;
                                                Ok("Prévision retirée.".to_string())
                                            })
                                        })>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().a("tresorerie.gerer").then(|| view! { <NouvellePrevision ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn NouvellePrevision(ecriture: Ecriture) -> impl IntoView {
    let jour_p = RwSignal::new(
        crate::noyau::temps::aujourdhui()
            .format("%Y-%m-%d")
            .to_string(),
    );
    let montant = RwSignal::new(String::new());
    let nature = RwSignal::new("paie".to_string());
    let libelle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let natures: Vec<(String, String)> = NATURES_PREVISION
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <details>
            <summary>"Ajouter une prévision"</summary>
            <ChampTexte id="tre-pv-date" libelle="Date prévue" valeur=jour_p genre="date"/>
            <ChampTexte id="tre-pv-montant" libelle="Montant (€, négatif pour un décaissement)" valeur=montant inputmode="decimal"/>
            <Selection id="tre-pv-nature" libelle="Nature" valeur=nature options=natures/>
            <ChampTexte id="tre-pv-libelle" libelle="Libellé" valeur=libelle/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_prevision(&jour_p.get_untracked(), &montant.get_untracked(), &nature.get_untracked(), &libelle.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().tre_saisir_prevision(&b).await?;
                            Ok("Prévision ajoutée.".to_string())
                        })
                    }
                }
            })>"Ajouter"</Bouton>
        </details>
    }
}
