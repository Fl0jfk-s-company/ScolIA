//! Caisse de guichet (socle 25, lots P1a à P1c) : `/web/comptabilite/caisse-guichet`. Les caisses de l'accueil et du secrétariat
//! (session, fond, encaissements en espèces, apports, retraits, remises en banque, clôture comptée par coupures), les enveloppes
//! déposées à l'accueil puis comptées par la comptabilité, et les bordereaux de remise de chèques. L'écran n'ajoute aucune règle :
//! droits `facturation.*`, plafond des espèces, double comptage au-delà de 500 € et motif d'écart sont ceux du serveur. Aucun IBAN.

pub(crate) mod modele;

use ent_types::paiements_caisse::{CaisseDto, EnveloppeDto, SessionDto};
use ent_types::paiements_reglement::ReglementListeDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, Variante,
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

type Reglements = LocalResource<Result<Vec<ReglementListeDto>, ApiError>>;

/// Règlements pas encore passés à l'étape suivante : espèces à encaisser, ou chèques à remettre. Rien n'est demandé au serveur sans
/// le droit d'agir, seul à en avoir l'usage.
fn a_remettre(version: RwSignal<u32>, moyen: &'static str) -> Reglements {
    let moteur = use_droits_moteur();
    LocalResource::new(move || {
        let _ = version.get();
        let agir = moteur.get().a("facturation.gerer");
        async move {
            if agir {
                session::client().reglements_a_remettre(moyen).await
            } else {
                Ok(Vec::new())
            }
        }
    })
}

#[component]
pub fn PageCaisseGuichet() -> impl IntoView {
    let section = RwSignal::new("caisses".to_string());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let moteur = use_droits_moteur();
    let options = vec![
        OptionSegment::new("caisses", "Caisses"),
        OptionSegment::new("enveloppes", "Enveloppes de l'accueil"),
        OptionSegment::new("remises", "Remises de chèques"),
    ];
    // Sans lecture des finances (accueil, secrétariat : seulement `facturation.guichet`), l'écran se réduit au dépôt d'une enveloppe.
    view! {
        <Title text="Caisse de guichet"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Caisse de guichet".to_string()
            sous_titre="Espèces et chèques reçus au guichet : une session de caisse par jour, comptée à la clôture, puis les chèques remis à la banque par bordereau.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || if moteur.get().peut_lire_facturation() {
            view! {
                <Segmente nom="gch-section" legende="Section" options=options.clone() valeur=section/>
                {move || match section.get().as_str() {
                    "enveloppes" => view! { <Enveloppes version=version ecriture=ecriture/> }.into_any(),
                    "remises" => view! { <Remises version=version ecriture=ecriture/> }.into_any(),
                    _ => view! { <Caisses version=version ecriture=ecriture/> }.into_any(),
                }}
            }.into_any()
        } else {
            view! {
                <p class="texte-attenue">"Votre profil enregistre les enveloppes déposées à l'accueil ; la comptabilité les réceptionne."</p>
                <NouvelleEnveloppe ecriture=ecriture/>
            }.into_any()
        }}
    }
}

// ───────────────────────── caisses ─────────────────────────

#[component]
fn Caisses(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let reglements = a_remettre(version, "especes");
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().gch_caisses().await }
    });
    view! {
        {move || moteur.get().a("facturation.gerer").then(|| view! { <NouvelleCaisse ecriture=ecriture/> })}
        <section aria-labelledby="gch-c">
            <h2 id="gch-c" class="vs-section-titre">"Caisses"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des caisses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune caisse" message="Créez la caisse de l'accueil, puis ouvrez une session chaque jour."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <Caisse c=c version=version ecriture=ecriture reglements=reglements/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn NouvelleCaisse(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let nature = RwSignal::new("permanente".to_string());
    let erreur = RwSignal::new(None::<String>);
    let natures = vec![
        ("permanente".to_string(), "Permanente".to_string()),
        (
            "temporaire".to_string(),
            "Temporaire (voyage, fête…)".to_string(),
        ),
    ];
    view! {
        <details>
            <summary>"Créer une caisse"</summary>
            <ChampTexte id="gch-nc-libelle" libelle="Libellé" valeur=libelle/>
            <ChampTexte id="gch-nc-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <Selection id="gch-nc-nature" libelle="Nature" valeur=nature options=natures/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_caisse(&libelle.get_untracked(), &lieu.get_untracked(), &nature.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().gch_creer_caisse(&b).await?;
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
    c: CaisseDto,
    version: RwSignal<u32>,
    ecriture: Ecriture,
    reglements: Reglements,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = c.id;
    let texte = phrase_caisse(&c);
    let active = c.etat == "active";
    let session_ouverte = c.session_ouverte_id;
    view! {
        <article class="pile carte" aria-label=c.libelle.clone()>
            <h3>{c.libelle.clone()}</h3>
            <p>{texte}</p>
            {match session_ouverte {
                Some(s) => view! { <SessionOuverte caisse=id session=s version=version ecriture=ecriture reglements=reglements/> }.into_any(),
                None if active => view! {
                    {move || moteur.get().a("facturation.gerer").then(|| view! {
                        <div class="rangee">
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().gch_ouvrir_caisse(id).await?;
                                    Ok("Session ouverte : le fond reprend le compté de la dernière clôture.".to_string())
                                })
                            })>"Ouvrir la caisse"</Bouton>
                            <BoutonConfirme id=format!("gch-arch-{id}") libelle="Archiver la caisse" titre="Archiver cette caisse ?"
                                message="Elle n'accepte plus de session. Son historique est conservé."
                                desactive=ecriture.en_cours
                                on_confirmer=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().gch_archiver_caisse(id).await?;
                                        Ok("Caisse archivée.".to_string())
                                    })
                                })/>
                        </div>
                    })}
                }.into_any(),
                None => view! { <p class="texte-attenue">"Caisse archivée : plus aucune session."</p> }.into_any(),
            }}
        </article>
    }
}

#[component]
fn SessionOuverte(
    caisse: Uuid,
    session: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
    reglements: Reglements,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let infos = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().gch_session(session).await }
    });
    let journal = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().gch_journal(session).await }
    });
    view! {
        {move || match infos.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de la session…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| infos.refetch())/> }.into_any(),
            Some(Ok(s)) => view! { <p><strong>{phrase_session(&s)}</strong></p> }.into_any(),
        }}
        <h4>"Mouvements de la session"</h4>
        {move || match journal.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun mouvement."</p> }.into_any(),
            Some(Ok(l)) => { let corriges = mouvements_corriges(&l); view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|m| {
                        let mid = m.id;
                        let corrige = corriges.contains(&mid);
                        let contre_passable = !corrige && m.nature != "contre_passation";
                        let t = phrase_mouvement(&m, corrige);
                        view! {
                            <li class="voy-ligne">
                                <span>{t}</span>
                                {move || (contre_passable && moteur.get().a("facturation.gerer")).then(|| view! { <ContrePasser id=mid ecriture=ecriture/> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any() }
        }}
        {move || moteur.get().a("facturation.gerer").then(|| view! {
            <NouveauMouvement caisse=caisse ecriture=ecriture reglements=reglements/>
            {move || match infos.get() {
                Some(Ok(s)) => view! { <Cloture session=s ecriture=ecriture/> }.into_any(),
                _ => ().into_any(),
            }}
        })}
    }
}

#[component]
fn ContrePasser(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Contre-passer"</summary>
            <ChampTexte id=format!("gch-cp-{id}") libelle="Motif" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_motif(&motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().gch_contre_passer(id, &b).await?;
                            Ok("Mouvement contre-passé.".to_string())
                        })
                    }
                }
            })>"Contre-passer"</Bouton>
        </details>
    }
}

#[component]
fn NouveauMouvement(caisse: Uuid, ecriture: Ecriture, reglements: Reglements) -> impl IntoView {
    let nature = RwSignal::new("encaissement".to_string());
    let montant = RwSignal::new(String::new());
    let reglement = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let recharges =
        LocalResource::new(|| async { session::client().gch_recharges_a_entrer().await });
    let natures = vec![
        (
            "encaissement".to_string(),
            "Encaisser des espèces (règlement ou recharge de cantine)".to_string(),
        ),
        ("apport".to_string(), "Apport de monnaie".to_string()),
        ("retrait".to_string(), "Retrait".to_string()),
        (
            "remise_banque".to_string(),
            "Remise des espèces en banque".to_string(),
        ),
    ];
    view! {
        <details>
            <summary>"Enregistrer un mouvement"</summary>
            <Selection id=format!("gch-mv-nature-{caisse}") libelle="Nature" valeur=nature options=natures/>
            {move || if nature.get() == "encaissement" {
                match reglements.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des règlements…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglements.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Choisir un règlement".to_string())];
                        options.extend(l.iter().map(|r| (r.id.to_string(), phrase_reglement(r))));
                        if let Some(Ok(r)) = recharges.get() {
                            options.extend(r.iter().map(|x| (
                                format!("recharge:{}", x.id),
                                format!("Recharge cantine de {} — {} le {}", x.eleve, euros(x.montant_centimes), x.jour.format("%d/%m/%Y")),
                            )));
                        }
                        view! { <Selection id=format!("gch-mv-reg-{caisse}") libelle="Règlement en espèces" valeur=reglement options=options/> }.into_any()
                    }
                }
            } else {
                view! {
                    <ChampTexte id=format!("gch-mv-montant-{caisse}") libelle="Montant (€)" valeur=montant inputmode="decimal"/>
                    <ChampTexte id=format!("gch-mv-ref-{caisse}") libelle="Référence du bordereau (remise en banque)" valeur=reference/>
                    <ChampTexte id=format!("gch-mv-motif-{caisse}") libelle="Motif (obligatoire pour un apport ou un retrait)" valeur=motif/>
                }.into_any()
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_mouvement(&nature.get_untracked(), &montant.get_untracked(), &reglement.get_untracked(), &reference.get_untracked(), &motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer_unique("La réponse n'est pas arrivée : regardez les mouvements de la session avant de recommencer.", async move {
                            session::client().gch_mouvement(caisse, &b).await?;
                            Ok("Mouvement enregistré.".to_string())
                        })
                    }
                }
            })>"Enregistrer"</Bouton>
        </details>
    }
}

/// Saisie du comptage par coupure : une quantité par pièce ou billet, le total se calcule à l'écran.
#[component]
fn GrilleComptage(
    prefixe: String,
    titre: String,
    valeurs: StoredValue<Vec<(i32, RwSignal<String>)>>,
) -> impl IntoView {
    let total = Memo::new(move |_| {
        let l: Vec<(i32, i32)> = valeurs
            .get_value()
            .iter()
            .map(|(c, s)| (*c, quantite_depuis_saisie(&s.get()).unwrap_or(0)))
            .collect();
        total_comptage(&l)
    });
    view! {
        <fieldset class="pile">
            <legend>{titre}</legend>
            {valeurs.get_value().into_iter().map(|(c, s)| {
                let id = format!("{prefixe}-{c}");
                view! { <ChampTexte id=id libelle=format!("Nombre de {}", libelle_coupure(c)) valeur=s inputmode="numeric"/> }
            }).collect_view()}
            <p><strong>{move || format!("Total compté : {}", euros(total.get()))}</strong></p>
        </fieldset>
    }
}

fn lire_grille(v: &[(i32, RwSignal<String>)]) -> Result<Vec<(i32, i32)>, String> {
    v.iter()
        .map(|(c, s)| quantite_depuis_saisie(&s.get_untracked()).map(|q| (*c, q)))
        .collect()
}

#[component]
fn Cloture(session: SessionDto, ecriture: Ecriture) -> impl IntoView {
    let id = session.id;
    let theorique = session.solde_theorique_centimes;
    let premier = StoredValue::new(
        COUPURES
            .iter()
            .map(|c| (*c, RwSignal::new(String::new())))
            .collect::<Vec<_>>(),
    );
    let second = StoredValue::new(
        COUPURES
            .iter()
            .map(|c| (*c, RwSignal::new(String::new())))
            .collect::<Vec<_>>(),
    );
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let double = Memo::new(move |_| {
        let l: Vec<(i32, i32)> = premier
            .get_value()
            .iter()
            .map(|(c, s)| (*c, quantite_depuis_saisie(&s.get()).unwrap_or(0)))
            .collect();
        double_comptage_attendu(theorique, total_comptage(&l))
    });
    view! {
        <details>
            <summary>"Clôturer la session (compter la caisse)"</summary>
            <p class="texte-attenue">{format!("Solde théorique : {}. Comptez ce qu'il y a dans le tiroir, coupure par coupure.", euros(theorique))}</p>
            <GrilleComptage prefixe=format!("gch-cl1-{id}") titre="Comptage".to_string() valeurs=premier/>
            {move || double.get().then(|| view! {
                <Alerte niveau=Niveau::Info titre="Second comptage">"Au-delà de 500 €, un second comptage identique est exigé."</Alerte>
                <GrilleComptage prefixe=format!("gch-cl2-{id}") titre="Second comptage".to_string() valeurs=second/>
            })}
            <ChampTexte id=format!("gch-cl-motif-{id}") libelle="Motif de l'écart (si le compté diffère du théorique)" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <BoutonConfirme id=format!("gch-cl-{id}") libelle="Clôturer la session" titre="Clôturer cette session ?"
                message="Le comptage est définitif : la session ne se rouvre pas. Un nouveau fond sera repris à la prochaine ouverture."
                desactive=ecriture.en_cours
                on_confirmer=Callback::new(move |_| {
                    let l1 = lire_grille(&premier.get_value());
                    let l2 = lire_grille(&second.get_value());
                    match (l1, l2) {
                        (Ok(a), Ok(b)) => match composer_cloture(theorique, &a, &b, &motif.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(corps) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    let s = session::client().gch_cloturer(id, &corps).await?;
                                    Ok(phrase_session(&s))
                                })
                            }
                        },
                        (Err(m), _) | (_, Err(m)) => erreur.set(Some(m)),
                    }
                })/>
        </details>
    }
}

// ───────────────────────── enveloppes ─────────────────────────

#[component]
fn Enveloppes(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().gch_enveloppes().await }
    });
    view! {
        {move || (moteur.get().a("facturation.guichet") || moteur.get().a("facturation.gerer")).then(|| view! { <NouvelleEnveloppe ecriture=ecriture/> })}
        <section aria-labelledby="gch-e">
            <h2 id="gch-e" class="vs-section-titre">"Enveloppes"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des enveloppes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune enveloppe" message="L'accueil enregistre ici ce qu'une famille dépose, avec un reçu."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| view! { <LigneEnveloppe e=e ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn NouvelleEnveloppe(ecriture: Ecriture) -> impl IntoView {
    let moyen = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let depose_par = RwSignal::new(String::new());
    // Reste affiché après la notification : ce numéro se recopie sur le reçu et sur l'enveloppe.
    let recu = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let moyens = vec![
        (String::new(), "Choisir le moyen…".to_string()),
        ("cheque".to_string(), "Chèque".to_string()),
        ("especes".to_string(), "Espèces".to_string()),
        ("autre".to_string(), "Autre".to_string()),
    ];
    view! {
        <details open>
            <summary>"Recevoir une enveloppe"</summary>
            <div aria-live="polite">{move || recu.get().map(|m| view! {
                <Alerte niveau=Niveau::Succes titre="Dernière enveloppe enregistrée">{m}</Alerte>
            })}</div>
            <ChampTexte id="gch-ne-nom" libelle="De la part de (famille ou élève)" valeur=depose_par requis=true/>
            <Selection id="gch-ne-moyen" libelle="Moyen de paiement" valeur=moyen options=moyens/>
            <ChampTexte id="gch-ne-montant" libelle="Montant déclaré (€)" valeur=montant inputmode="decimal"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_enveloppe(&moyen.get_untracked(), &montant.get_untracked(), &depose_par.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer_unique("La réponse n'est pas arrivée : l'enveloppe est peut-être déjà enregistrée. Vérifiez avec la comptabilité avant de recommencer.", async move {
                            let e = session::client().gch_recevoir_enveloppe(&b).await?;
                            // Formulaire vidé : un second clic n'enregistre pas la même enveloppe deux fois.
                            let _ = montant.try_set(String::new());
                            let _ = depose_par.try_set(String::new());
                            let _ = moyen.try_set(String::new());
                            let _ = recu.try_set(Some(format!(
                                "Reçu n° {} · {}{}. À noter sur l'enveloppe et à remettre au déposant.",
                                e.numero_recu,
                                euros(e.montant_declare_centimes),
                                e.depose_par.as_deref().map(|d| format!(" · {d}")).unwrap_or_default(),
                            )));
                            Ok(format!("Enveloppe enregistrée : reçu n° {}.", e.numero_recu))
                        })
                    }
                }
            })>"Enregistrer l'enveloppe"</Bouton>
        </details>
    }
}

#[component]
fn LigneEnveloppe(e: EnveloppeDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = e.id;
    let declare = e.montant_declare_centimes;
    let a_remettre = e.statut == "a_remettre";
    let compte = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let motif_annulation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let t = phrase_enveloppe(&e);
    let saisie = adresse_saisie_reglement(&e);
    view! {
        <li class="voy-ligne">
            <span>{t}</span>
            {move || saisie.clone().filter(|_| moteur.get().a("facturation.gerer")).map(|h| view! {
                " " <a href=h>"Saisir le règlement"</a>
            })}
            {move || (a_remettre && moteur.get().a("facturation.gerer")).then(|| view! {
                <details>
                    <summary>"Réceptionner ou annuler"</summary>
                    <ChampTexte id=format!("gch-re-compte-{id}") libelle="Montant compté (€)" valeur=compte inputmode="decimal"/>
                    <ChampTexte id=format!("gch-re-motif-{id}") libelle="Motif de l'écart (si le compté diffère du déclaré)" valeur=motif/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_reception(declare, &compte.get_untracked(), &motif.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().gch_receptionner_enveloppe(id, &b).await?;
                                    Ok("Enveloppe réceptionnée.".to_string())
                                })
                            }
                        }
                    })>"Réceptionner"</Bouton>
                    <ChampTexte id=format!("gch-an-motif-{id}") libelle="Motif d'annulation" valeur=motif_annulation/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_motif(&motif_annulation.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(b) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().gch_annuler_enveloppe(id, &b).await?;
                                    Ok("Enveloppe annulée.".to_string())
                                })
                            }
                        }
                    })>"Annuler l'enveloppe"</Bouton>
                </details>
            })}
        </li>
    }
}

// ───────────────────────── remises de chèques ─────────────────────────

#[component]
fn Remises(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let reglements = a_remettre(version, "cheque");
    let ouverte = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().gch_remises().await }
    });
    view! {
        {move || moteur.get().a("facturation.gerer").then(|| view! { <NouvelleRemise ecriture=ecriture reglements=reglements/> })}
        {move || ouverte.get().map(|id| view! { <Bordereau id=id fermer=Callback::new(move |()| ouverte.set(None))/> })}
        <section aria-labelledby="gch-r">
            <h2 id="gch-r" class="vs-section-titre">"Bordereaux de remise"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des remises…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune remise" message="Cochez les chèques reçus pour les remettre à la banque en un bordereau."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|r| {
                            let t = phrase_remise(&r);
                            let (id, numero) = (r.id, r.numero);
                            view! {
                                <li class="voy-ligne">
                                    <span>{t}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(Some(id)))>
                                        {format!("Ouvrir le bordereau n° {numero}")}
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Le bordereau à porter à la banque : seul ce bloc s'imprime.
#[component]
fn Bordereau(id: Uuid, fermer: Callback<()>) -> impl IntoView {
    let detail = LocalResource::new(move || async move { session::client().gch_remise(id).await });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Ouverture du bordereau…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(r)) => view! {
                <section class="pile carte impression" aria-labelledby="gch-bord">
                    <h2 id="gch-bord" class="vs-section-titre">{format!("Remise de chèques n° {}", r.numero)}</h2>
                    <p>{r.etablissement.clone()}" — préparée le "{r.cree_le.format("%d/%m/%Y").to_string()}</p>
                    <table class="ui-tableau">
                        <caption class="ui-sr">"Chèques de la remise"</caption>
                        <thead><tr><th scope="col">"Famille"</th><th scope="col">"Chèque"</th><th scope="col">"Reçu le"</th><th scope="col">"Montant"</th></tr></thead>
                        <tbody>
                            {r.lignes.iter().map(|l| view! {
                                <tr>
                                    <td>{l.famille.clone()}</td>
                                    <td>{l.reference.clone().unwrap_or_else(|| "numéro non saisi".into())}</td>
                                    <td>{l.recu_le.format("%d/%m/%Y").to_string()}</td>
                                    <td>{euros(l.montant_centimes)}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                    <p><strong>{format!("{} chèque(s), total {}", r.nombre, euros(r.total_centimes))}</strong></p>
                    <p>"Compte à créditer : ________________   Date de dépôt : ________   Signature : ________________"</p>
                    <div class="rangee sans-impression">
                        <Bouton on_click=Callback::new(move |_| imprimer())>"Imprimer"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| fermer.run(()))>"Fermer"</Bouton>
                    </div>
                </section>
            }.into_any(),
        }}
    }
}

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}

#[component]
fn NouvelleRemise(ecriture: Ecriture, reglements: Reglements) -> impl IntoView {
    // Une case par chèque affiché. La liste repart de zéro à chaque relecture : un chèque déjà remis ne reste pas coché en coulisse.
    let cases = RwSignal::new(Vec::<(Uuid, RwSignal<bool>)>::new());
    let cochees = Memo::new(move |_| {
        cases
            .get()
            .into_iter()
            .filter(|(_, c)| c.try_get() == Some(true))
            .map(|(id, _)| id)
            .collect::<Vec<Uuid>>()
    });
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details open>
            <summary>"Préparer un bordereau de remise"</summary>
            {move || match reglements.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des chèques…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglements.refetch())/> }.into_any(),
                Some(Ok(a_remettre)) => {
                    let nouvelles: Vec<(Uuid, RwSignal<bool>)> =
                        a_remettre.iter().map(|r| (r.id, RwSignal::new(false))).collect();
                    cases.set(nouvelles.clone());
                    if a_remettre.is_empty() {
                        view! { <p class="texte-attenue">"Aucun chèque en attente de remise."</p> }.into_any()
                    } else {
                        let tous = StoredValue::new(a_remettre.clone());
                        let toutes = StoredValue::new(nouvelles.clone());
                        view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                let l = toutes.get_value();
                                let cocher = !l.iter().all(|(_, c)| c.get_untracked());
                                l.iter().for_each(|(_, c)| c.set(cocher));
                            })>"Tout cocher ou décocher"</Bouton>
                            <ul class="voy-liste voy-liste--simple">
                                {a_remettre.into_iter().zip(nouvelles).map(|(r, (rid, coche))| {
                                    view! { <li><Case id=format!("gch-rm-{rid}") libelle=phrase_reglement(&r) coche=coche/></li> }
                                }).collect_view()}
                            </ul>
                            <p aria-live="polite">{move || {
                                let c = cochees.get();
                                format!("{} chèque(s) coché(s), {}", c.len(), euros(somme_cochees(&tous.get_value(), &c)))
                            }}</p>
                        }.into_any()
                    }
                }
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_remise(&cochees.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().gch_creer_remise(&b).await?;
                            Ok(format!("Bordereau n° {} créé : {} chèque(s), {}.", r.numero, r.nombre, euros(r.total_centimes)))
                        })
                    }
                }
            })>"Créer le bordereau"</Bouton>
        </details>
    }
}
