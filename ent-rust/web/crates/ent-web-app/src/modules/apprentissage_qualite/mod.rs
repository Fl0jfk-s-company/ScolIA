//! `/web/apprentissage/qualite` : taxe d'apprentissage (habilitation de la campagne, versements annoncés puis reçus, bilan) et
//! participation de l'UFA au conseil de perfectionnement du CFA partenaire (socle 51, lot PBA12-M1). Le serveur juge le droit
//! (`postbac.unites`) et toutes les règles. Aucune donnée d'apprenant n'est saisie ni affichée ici (R-PBA38).

pub mod modele;

use ent_web_api::{
    lien_campagne_entreprises, lien_remerciement_taxe, ApiError, BilanTaxeApi, HabilitationTaxeApi,
    ParticipantPerfectionnementApi, ReunionPerfectionnementApi, VersementTaxeApi,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_cfa::uuid_saisi;
use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    campagne_saisie, centimes_en_texte, libelle_presence, libelle_qualite,
    libelle_statut_habilitation, montant_saisi, texte_convocation, texte_ecart,
};

pub const ADRESSE_APPRENTISSAGE_QUALITE: &str = "/web/apprentissage/qualite";

/// Champ optionnel : vide = absent.
fn optionnel(texte: &str) -> Option<String> {
    let t = texte.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn uuid_optionnel(texte: &str) -> Result<Option<Uuid>, String> {
    if texte.trim().is_empty() {
        Ok(None)
    } else {
        uuid_saisi(texte).map(Some)
    }
}

#[component]
pub fn PageApprentissageQualite() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Taxe d'apprentissage et conseil de perfectionnement"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Taxe d'apprentissage et conseil de perfectionnement".to_string()
            sous_titre="Habilitation et versements de la taxe d'apprentissage ; réunions du conseil de perfectionnement du CFA partenaire.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! {
                <p><a href="/web/apprentissage">"Suivi des apprentis"</a></p>
                <Taxe/>
                <Conseil/>
            }.into_any(),
        }}
    }
}

// ───────────── Taxe d'apprentissage ─────────────

#[component]
fn Taxe() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().taxe_campagnes().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let campagne = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c = match campagne_saisie(&campagne.get_untracked()) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client().taxe_ouvrir_campagne(c).await?;
            Ok(format!("Campagne {c} ouverte."))
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="tx-titre">
            <h2 id="tx-titre" class="vs-section-titre">"Taxe d'apprentissage"</h2>
            <p>"Un établissement peut être bénéficiaire du solde de la taxe quel que soit son modèle d'apprentissage. Aucune donnée d'apprenant n'entre ici."</p>
            <form class="fgc-formulaire" on:submit=ouvrir novalidate=true>
                <ChampTexte id="tx-c" libelle="Ouvrir la campagne de l'année" valeur=campagne inputmode="numeric" aide="Par exemple 2028." requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Ouvrir la campagne"</Bouton></div>
            </form>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès à la taxe d'apprentissage."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Aucune campagne de taxe n'est ouverte."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|h| view! { <UneCampagne habilitation=h ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "habilitee" => TonEtat::Ok,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    }
}

#[component]
fn UneCampagne(habilitation: HabilitationTaxeApi, ecriture: Ecriture) -> impl IntoView {
    let c = habilitation.campagne;
    let statut = habilitation.statut.clone();
    let refusee = statut == "refusee";
    view! {
        <article class="pile carte">
            <h3>
                {format!("Campagne {c} ")}
                <Badge libelle=libelle_statut_habilitation(&statut) ton=ton_statut(&statut)/>
            </h3>
            {habilitation.deposee_le.map(|d| view! { <p>"Déposée le "{d.to_string()}{habilitation.reference.clone().map(|r| format!(" (référence {r})"))}"."</p> })}
            {habilitation.decision_le.map(|d| view! { <p>"Décision du "{d.to_string()}"."</p> })}
            {match statut.as_str() {
                "a_deposer" => view! { <FormDepot campagne=c ecriture=ecriture/> }.into_any(),
                "deposee" => view! { <FormDecision campagne=c ecriture=ecriture/> }.into_any(),
                _ => ().into_any(),
            }}
            {(!refusee).then(|| view! {
                <p><a href=lien_campagne_entreprises(c) download="">"Publipostage aux entreprises partenaires (CSV, sans donnée d'apprenant)"</a></p>
                <Rappel campagne=c ecriture=ecriture/>
                <Versements campagne=c/>
            })}
        </article>
    }
}

/// PBA-256 : date à laquelle la direction est prévenue de la campagne SOLTéA (à défaut le 1er avril).
#[component]
fn Rappel(campagne: i16, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <ChampTexte id=format!("ra-{campagne}") libelle="Rappel à la direction le" valeur=jour aide="AAAA-MM-JJ ; à défaut le 1er avril"/>
        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
        <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            match date_saisie(&jour.get_untracked()) {
                Ok(d) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().taxe_rappel(campagne, d).await?;
                        Ok("Date de rappel enregistrée.".to_string())
                    });
                }
                Err(e) => erreur.set(Some(e)),
            }
        })>"Régler le rappel"</Bouton></div>
    }
}

#[component]
fn FormDepot(campagne: i16, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let preuve = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if jour.get_untracked().is_empty() {
            jour.set(aujourdhui().to_string());
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let p = match uuid_optionnel(&preuve.get_untracked()) {
            Ok(p) => p,
            Err(m) => return erreur.set(Some(m)),
        };
        let r = optionnel(&reference.get_untracked());
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .taxe_deposer(campagne, d, r.as_deref(), p)
                .await?;
            Ok(format!("Dépôt de la campagne {campagne} enregistré."))
        });
    };
    view! {
        <details>
            <summary>"Enregistrer le dépôt de la demande d'habilitation"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("tx-dj-{campagne}") libelle="Déposée le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("tx-dr-{campagne}") libelle="Référence du dépôt" valeur=reference aide="80 caractères au plus."/>
                <ChampTexte id=format!("tx-dp-{campagne}") libelle="Identifiant de la pièce (accusé de dépôt)" valeur=preuve aide="Facultatif ; pièce déjà déposée."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le dépôt"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormDecision(campagne: i16, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if jour.get_untracked().is_empty() {
            jour.set(aujourdhui().to_string());
        }
    });
    let choix = RwSignal::new(None::<bool>);
    let decider = move |habilitee: bool| {
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        choix.set(None);
        ecriture.lancer(async move {
            session::client()
                .taxe_decider(campagne, habilitee, d)
                .await?;
            Ok(if habilitee {
                format!("Campagne {campagne} : habilitation enregistrée.")
            } else {
                format!("Campagne {campagne} : refus enregistré.")
            })
        });
    };
    view! {
        <details>
            <summary>"Enregistrer la décision"</summary>
            <p>"La décision est définitive : elle ne se corrige pas."</p>
            <ChampTexte id=format!("tx-dc-{campagne}") libelle="Décision du" valeur=jour aide="AAAA-MM-JJ" requis=true/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            {move || match choix.get() {
                None => view! {
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choix.set(Some(true)))>"Habilité"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choix.set(Some(false)))>"Refusée"</Bouton>
                    </div>
                }.into_any(),
                Some(h) => view! {
                    <p role="status">{if h { "Confirmer l'habilitation (définitive) ?" } else { "Confirmer le refus (définitif) ?" }}</p>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(h))>"Confirmer"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choix.set(None))>"Revenir"</Bouton>
                    </div>
                }.into_any(),
            }}
        </details>
    }
}

#[component]
fn Versements(campagne: i16) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().taxe_versements(campagne).await },
        );
    let bilan =
        LocalResource::new(move || async move { session::client().taxe_bilan(campagne).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        bilan.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecr/>
        <h4>"Versements"</h4>
        {move || match bilan.get() {
            Some(Ok(b)) => view! { <BilanTexte bilan=b/> }.into_any(),
            _ => ().into_any(),
        }}
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun versement" message="Aucun versement n'est annoncé pour cette campagne."/> }.into_any(),
            Some(Ok(l)) => view! { <ul>{l.into_iter().map(|v| view! { <UnVersement versement=v ecriture=ecr/> }).collect_view()}</ul> }.into_any(),
        }}
        <FormVersement campagne=campagne ecriture=ecr/>
    }
}

#[component]
fn BilanTexte(bilan: BilanTaxeApi) -> impl IntoView {
    view! {
        <p role="status">
            "Annoncé : "{centimes_en_texte(bilan.annonce_centimes)}" · reçu : "{centimes_en_texte(bilan.recu_centimes)}
            {(bilan.annonce_recus_centimes > 0).then(|| format!(" ({})", texte_ecart(bilan.ecart_centimes)))}
            " · en attente : "{bilan.en_attente}" versement(s), "{centimes_en_texte(bilan.en_attente_centimes)}"."
        </p>
    }
}

#[component]
fn UnVersement(versement: VersementTaxeApi, ecriture: Ecriture) -> impl IntoView {
    let id = versement.id;
    let recu = versement.recu_le.is_some();
    let jour = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if jour.get_untracked().is_empty() {
            jour.set(aujourdhui().to_string());
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let m = match montant_saisi(&montant.get_untracked()) {
            Ok(m) => m,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().taxe_recevoir_versement(id, d, m).await?;
            Ok("Réception enregistrée.".to_string())
        });
    };
    view! {
        <li>
            {versement.verseur_libelle}" : "{centimes_en_texte(versement.montant_annonce_centimes)}" annoncés le "{versement.annonce_le.to_string()}
            {versement.reference.map(|r| format!(" (référence {r})"))}
            {match (versement.recu_le, versement.montant_recu_centimes, versement.ecart_centimes) {
                (Some(d), Some(m), Some(e)) => view! { <span>" — reçus le "{d.to_string()}" : "{centimes_en_texte(m)}" ("{texte_ecart(e)}")"</span> }.into_any(),
                _ => view! { <Badge libelle="En attente" ton=TonEtat::Avertissement/> }.into_any(),
            }}
            {recu.then(|| view! { " "<a href=lien_remerciement_taxe(id) download="">"Lettre de remerciement (PDF)"</a> })}
            {(!recu).then(|| view! {
                <details>
                    <summary>"Enregistrer la réception"</summary>
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        <ChampTexte id=format!("vr-j-{id}") libelle="Reçu le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                        <ChampTexte id=format!("vr-m-{id}") libelle="Montant reçu (euros)" valeur=montant requis=true aide="Un montant différent de l'annonce est accepté et signalé."/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la réception"</Bouton></div>
                    </form>
                </details>
            })}
        </li>
    }
}

#[component]
fn FormVersement(campagne: i16, ecriture: Ecriture) -> impl IntoView {
    let verseur = RwSignal::new(String::new());
    let siret = RwSignal::new(String::new());
    let unite = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if jour.get_untracked().is_empty() {
            jour.set(aujourdhui().to_string());
        }
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let v = verseur.get_untracked();
        if v.trim().is_empty() {
            return erreur.set(Some("Le verseur (entreprise) est obligatoire.".to_string()));
        }
        let m = match montant_saisi(&montant.get_untracked()) {
            Ok(m) => m,
            Err(e) => return erreur.set(Some(e)),
        };
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(e) => return erreur.set(Some(e)),
        };
        let u = match uuid_optionnel(&unite.get_untracked()) {
            Ok(u) => u,
            Err(e) => return erreur.set(Some(e)),
        };
        let (s, r) = (
            optionnel(&siret.get_untracked()),
            optionnel(&reference.get_untracked()),
        );
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .taxe_annoncer_versement(campagne, v.trim(), s.as_deref(), u, m, d, r.as_deref())
                .await?;
            Ok("Versement annoncé.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Annoncer un versement"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("vn-v-{campagne}") libelle="Entreprise qui verse" valeur=verseur requis=true/>
                <ChampTexte id=format!("vn-s-{campagne}") libelle="SIRET du verseur" valeur=siret aide="Facultatif ; 14 chiffres." inputmode="numeric"/>
                <ChampTexte id=format!("vn-m-{campagne}") libelle="Montant annoncé (euros)" valeur=montant requis=true/>
                <ChampTexte id=format!("vn-j-{campagne}") libelle="Annoncé le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("vn-u-{campagne}") libelle="Identifiant de l'unité bénéficiaire" valeur=unite aide="Facultatif ; copié depuis la page des unités."/>
                <ChampTexte id=format!("vn-r-{campagne}") libelle="Référence" valeur=reference aide="Facultatif ; 80 caractères au plus."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Annoncer le versement"</Bouton></div>
            </form>
        </details>
    }
}

// ───────────── Conseil de perfectionnement ─────────────

#[component]
fn Conseil() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().conseil_reunions().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let cfa = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let instance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c = match uuid_saisi(&cfa.get_untracked()) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        let d = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let o = objet.get_untracked();
        if o.trim().is_empty() {
            return erreur.set(Some("L'objet de la réunion est obligatoire.".to_string()));
        }
        let i = match uuid_optionnel(&instance.get_untracked()) {
            Ok(i) => i,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .conseil_creer_reunion(c, d, o.trim(), i)
                .await?;
            Ok("Réunion créée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cs-titre">
            <h2 id="cs-titre" class="vs-section-titre">"Conseil de perfectionnement du CFA partenaire"</h2>
            <p>"L'UFA participe au conseil de perfectionnement de son CFA partenaire : réunions, personnels convoqués, présence et compte rendu."</p>
            <form class="fgc-formulaire" on:submit=creer novalidate=true>
                <ChampTexte id="cs-cfa" libelle="Identifiant du CFA partenaire" valeur=cfa requis=true aide="Copié depuis la page des unités ; le CFA doit être partenaire d'une UFA de l'établissement."/>
                <ChampTexte id="cs-j" libelle="Date de la réunion" valeur=jour requis=true aide="AAAA-MM-JJ"/>
                <ChampTexte id="cs-o" libelle="Objet" valeur=objet requis=true aide="300 caractères au plus."/>
                <ChampTexte id="cs-i" libelle="Identifiant de l'instance (socle instances)" valeur=instance aide="Facultatif ; permet de convoquer d'un geste les membres en exercice de l'instance."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Créer la réunion"</Bouton></div>
            </form>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune réunion" message="Aucune réunion du conseil de perfectionnement n'est enregistrée."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|r| view! { <UneReunion reunion=r ecriture=ecr rafraichir=Callback::new(move |_| liste.refetch())/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn UneReunion(
    reunion: ReunionPerfectionnementApi,
    ecriture: Ecriture,
    rafraichir: Callback<()>,
) -> impl IntoView {
    let id = reunion.id;
    let annulee = reunion.annulee_le.is_some();
    let confirmer = RwSignal::new(false);
    let instance = reunion.instance_id;
    let objet = RwSignal::new(reunion.objet.clone());
    let piece_cr = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let completer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let o = objet.get_untracked();
        if o.trim().is_empty() {
            return erreur.set(Some("L'objet de la réunion est obligatoire.".to_string()));
        }
        let p = match uuid_optionnel(&piece_cr.get_untracked()) {
            Ok(p) => p,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .conseil_completer_reunion(id, o.trim(), p)
                .await?;
            Ok("Réunion mise à jour.".to_string())
        });
    };
    view! {
        <article class="pile carte">
            <h3>
                {reunion.reunion_le.to_string()}" — "{reunion.objet.clone()}" "
                {if annulee {
                    view! { <Badge libelle="Annulée" ton=TonEtat::Neutre/> }.into_any()
                } else {
                    view! { <Badge libelle=format!("{} présent(s) sur {}", reunion.presents, reunion.participants) ton=TonEtat::Neutre/> }.into_any()
                }}
            </h3>
            {reunion.compte_rendu_objet_id.map(|_| view! { <p>"Compte rendu déposé."</p> })}
            <Participants reunion=id annulee=annulee rafraichir=rafraichir/>
            {(instance.is_some() && !annulee).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            let r = session::client().conseil_convoquer_instance(id, "autre").await?;
                            Ok(texte_convocation(r.convoquees, r.ignorees))
                        });
                    })>"Convoquer les membres de l'instance"</Bouton>
                </div>
            })}
            {(!annulee).then(|| view! {
                <details>
                    <summary>"Compléter la réunion"</summary>
                    <form class="fgc-formulaire" on:submit=completer novalidate=true>
                        <ChampTexte id=format!("rn-o-{id}") libelle="Objet" valeur=objet requis=true/>
                        <ChampTexte id=format!("rn-p-{id}") libelle="Identifiant de la pièce du compte rendu" valeur=piece_cr aide="Facultatif ; pièce déjà déposée."/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton></div>
                    </form>
                </details>
                {move || if confirmer.get() {
                    view! {
                        <p role="status">"Annuler cette réunion ? La réunion reste consultable mais ne change plus."</p>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                confirmer.set(false);
                                ecriture.lancer(async move {
                                    session::client().conseil_annuler_reunion(id, aujourdhui()).await?;
                                    Ok("Réunion annulée (elle reste consultable).".to_string())
                                });
                            })>"Confirmer l'annulation"</Bouton>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(false))>"Revenir"</Bouton>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Annuler la réunion"</Bouton>
                        </div>
                    }.into_any()
                }}
            })}
        </article>
    }
}

#[component]
fn Participants(reunion: Uuid, annulee: bool, rafraichir: Callback<()>) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().conseil_participants(reunion).await },
        );
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        rafraichir.run(());
    }));
    let personne = RwSignal::new(String::new());
    let qualite = RwSignal::new("representant_ufa".to_string());
    let erreur = RwSignal::new(None::<String>);
    let convoquer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let p = match uuid_saisi(&personne.get_untracked()) {
            Ok(p) => p,
            Err(m) => return erreur.set(Some(m)),
        };
        let q = qualite.get_untracked();
        erreur.set(None);
        ecr.lancer(async move {
            session::client().conseil_convoquer(reunion, p, &q).await?;
            Ok("Personne convoquée.".to_string())
        });
    };
    let options = ["representant_ufa", "enseignant", "direction", "autre"]
        .iter()
        .map(|q| ((*q).to_string(), libelle_qualite(q).to_string()))
        .collect::<Vec<_>>();
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun participant convoqué."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul>{l.into_iter().map(|p| view! { <UnParticipant reunion=reunion participant=p ecriture=ecr annulee=annulee/> }).collect_view()}</ul> }.into_any(),
        }}
        {(!annulee).then(|| view! {
            <details>
                <summary>"Convoquer une personne"</summary>
                <form class="fgc-formulaire" on:submit=convoquer novalidate=true>
                    <ChampTexte id=format!("pc-p-{reunion}") libelle="Identifiant de la personne" valeur=personne requis=true aide="Copié depuis l'annuaire du personnel."/>
                    <Selection id=format!("pc-q-{reunion}") libelle="Qualité" valeur=qualite options=options/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Convoquer"</Bouton></div>
                </form>
            </details>
        })}
    }
}

#[component]
fn UnParticipant(
    reunion: Uuid,
    participant: ParticipantPerfectionnementApi,
    ecriture: Ecriture,
    annulee: bool,
) -> impl IntoView {
    let p = participant.personne_id;
    let marquer = move |presence: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .conseil_presence(reunion, p, presence)
                .await?;
            Ok(format!(
                "Présence enregistrée : {}.",
                libelle_presence(presence)
            ))
        });
    };
    view! {
        <li>
            {format!("{} {}", participant.prenom, participant.nom)}" — "{libelle_qualite(&participant.qualite)}" — "
            <Badge libelle=libelle_presence(&participant.presence) ton=TonEtat::Neutre/>
            {(!annulee).then(|| view! {
                <span class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| marquer("present"))>"Présent"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| marquer("excuse"))>"Excusé"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| marquer("absent"))>"Absent"</Bouton>
                </span>
            })}
        </li>
    }
}
