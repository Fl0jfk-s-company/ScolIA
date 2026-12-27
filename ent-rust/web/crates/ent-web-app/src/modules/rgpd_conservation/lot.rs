//! `/web/rgpd/conservation/lots/:id` : relire, choisir ce qui va aux archives, valider, viser, exécuter. Une seule
//! action principale à la fois.

use ent_web_api::conservation_types::{
    ConfirmationReq, ConservationMotifReq, LotDto, LotEchantillonDto, LotObjetDto, PieceJointeReq,
    PreparerVersementReq, RetirerDuLotReq, VisaReq,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, DroitsEnAttente, EnTetePage, EtatVide, LienBouton,
    Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::commun::{liste_etapes, ChampPiece, GesteAvecMotif, MotDePasse};
use super::modele::{
    annulation_possible, choix_archives_possible, corps_tri, date_saisie, etape, etapes, le_jour,
    libelle_etat_lot, libelle_sort, phrase_execution, retrait_possible, texte_recevable, Etape,
    CRITERES_TRI,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_phrase, majuscule};

/// Ce que la personne peut faire dans une relecture ; le serveur revérifie.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Droits {
    proposer: bool,
    valider: bool,
    viser: bool,
}

/// L'échantillon affiché, avec la relecture à laquelle il appartient.
type Echantillon = RwSignal<Option<(Uuid, LotEchantillonDto)>>;

#[component]
pub fn PageLotConservation() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let lot = LocalResource::new(move || {
        let _ = version.get();
        let i = id();
        async move {
            match i {
                Some(i) => session::client().rgpd_cons_lot(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    let echantillon: Echantillon = RwSignal::new(None);
    let moteur = use_droits_moteur();
    let droits = Memo::new(move |_| {
        moteur.with(|m| Droits {
            proposer: m.a_etablissement("conservation.lots.proposer"),
            valider: m.a_etablissement("conservation.lots.valider"),
            viser: m.a_etablissement("conservation.visa.saisir"),
        })
    });
    let attente = use_context::<DroitsEnAttente>();
    let attente = Memo::new(move |_| attente.is_some_and(|a| a.0.get()));
    view! {
        <Title text="Relecture avant suppression"/>
        <p><a href="/web/rgpd/conservation">"Retour à la fin de conservation"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match lot.get() {
            None => view! {
                <EnTetePage titre="Relecture avant suppression".to_string()/>
                <Squelette lignes=8 libelle="Chargement de la relecture…"/>
            }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EnTetePage titre="Relecture avant suppression".to_string()/>
                <EtatVide titre="Relecture introuvable" message="Elle n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href="/web/rgpd/conservation" variante=Variante::Secondaire>"Retour"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! {
                <EnTetePage titre="Relecture avant suppression".to_string()/>
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lot.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <Relecture l=l droits=droits.get() attente=attente.get() ecriture=ecriture echantillon=echantillon version=version/>
            }.into_any(),
        }}
    }
}

#[component]
fn Relecture(
    l: LotDto,
    droits: Droits,
    attente: bool,
    ecriture: Ecriture,
    echantillon: Echantillon,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = l.id;
    let e = etape(&l);
    let sous_titre = format!(
        "{} · dossiers : {} · au {}",
        libelle_sort(&l.sort),
        l.objets,
        le_jour(l.jour_de_reference)
    );
    let liste = etapes(&l);
    let retrait = droits.proposer && retrait_possible(&l);
    let en_relecture = matches!(l.etat.as_str(), "propose" | "en_relecture");
    let tri = e == Etape::Valider
        && choix_archives_possible(&l.sort)
        && (droits.valider || droits.proposer);
    let versement = l.objets_a_verser > 0
        && !matches!(l.etat.as_str(), "annule" | "en_execution" | "execute")
        && (droits.valider || droits.proposer);
    let annulable = droits.proposer && annulation_possible(&l.etat);
    let retires = l.objets_retires;
    let visa = l.visa.clone();
    let blocage = l.blocage.clone().unwrap_or_default();
    let action = match e {
        Etape::Relire | Etape::Valider | Etape::Visa | Etape::Executer if attente => {
            view! { <p role="status">"Vérification de vos droits…"</p> }.into_any()
        }
        Etape::Relire if droits.valider => view! {
            <p>"Commencez par regarder quelques dossiers, tirés au sort."</p>
            <BoutonEchantillon id=id ecriture=ecriture echantillon=echantillon
                variante=Variante::Primaire libelle="Afficher l'échantillon"/>
        }
        .into_any(),
        Etape::Valider if droits.valider => view! {
            <BoutonEchantillon id=id ecriture=ecriture echantillon=echantillon
                variante=Variante::Secondaire libelle="Afficher l'échantillon"/>
            <Validation id=id ecriture=ecriture/>
        }
        .into_any(),
        Etape::Relire | Etape::Valider => view! {
            <p>"Une personne habilitée à valider doit relire ces dossiers. Personne ne l'est au départ : donnez le droit « Relire un lot d'élimination et le valider » dans Rôles et droits, à deux personnes pour des dossiers d'élèves."</p>
        }
        .into_any(),
        Etape::AttendreAutre => view! {
            <Alerte niveau=Niveau::Info titre="Vous avez validé. Une autre personne doit valider aussi.".to_string()/>
        }
        .into_any(),
        Etape::Visa if droits.viser => view! { <Visa id=id ecriture=ecriture/> }.into_any(),
        Etape::Visa => view! {
            <p>"Le service d'archives doit donner son visa. Une personne habilitée le note ici."</p>
        }
        .into_any(),
        Etape::Executer if droits.valider => view! { <Execution l=l.clone() ecriture=ecriture/> }.into_any(),
        Etape::Executer => view! { <p>"La relecture est prête. Une personne habilitée doit l'exécuter."</p> }
            .into_any(),
        Etape::Bloque => view! {
            <Alerte niveau=Niveau::Avertissement titre="Exécution impossible pour le moment".to_string()>
                <p>{blocage}</p>
            </Alerte>
        }
        .into_any(),
        Etape::EnCours => view! {
            <Alerte niveau=Niveau::Info titre="Exécution en cours".to_string()/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| version.update(|v| *v += 1))>
                "Actualiser"
            </Bouton>
        }
        .into_any(),
        Etape::Termine => view! { <Resultat l=l.clone()/> }.into_any(),
        Etape::Annule => view! {
            <Alerte niveau=Niveau::Info titre="Relecture annulée. Rien n'a été supprimé.".to_string()/>
        }
        .into_any(),
    };
    view! {
        <EnTetePage
            surtitre="Relecture avant suppression".to_string()
            titre=majuscule(&l.libelle)
            sous_titre=sous_titre
        />
        <p><Badge libelle=libelle_etat_lot(&l.etat) ton=TonEtat::Info/></p>
        <p>{l.effet.clone()}</p>
        {(retires > 0).then(|| view! { <p class="texte-attenue">{format!("Dossiers retirés : {retires}")}</p> })}
        <section class="classe-section" aria-labelledby="lot-etapes">
            <h2 id="lot-etapes">"Étapes"</h2>
            {liste_etapes(liste)}
        </section>
        <section class="classe-section" aria-labelledby="lot-action">
            <h2 id="lot-action">"Maintenant"</h2>
            {visa.map(|v| view! {
                <p>{format!("Visa {} du {}, {}.", v.reference, le_jour(v.date), v.service)}</p>
            })}
            {action}
        </section>
        {move || echantillon.with(|x| {
            x.as_ref()
                .filter(|(lot, _)| *lot == id && en_relecture)
                .map(|(_, s)| s.clone())
        }).map(|s| view! {
            <Objets id=id s=s retrait=retrait ecriture=ecriture echantillon=echantillon/>
        })}
        {tri.then(|| view! { <Tri id=id ecriture=ecriture echantillon=echantillon/> })}
        {versement.then(|| view! { <Versement id=id gardes=l.objets_a_verser ecriture=ecriture/> })}
        <section class="classe-section" aria-labelledby="lot-bordereau">
            <h2 id="lot-bordereau">"La liste complète"</h2>
            <div class="rgpd-carte__actions">
                <a class="ui-btn ui-btn--secondaire" href=format!("/web/api/rgpd/conservation/lots/{id}/bordereau.pdf") download="bordereau.pdf">"Bordereau en PDF"</a>
                <a class="ui-btn ui-btn--secondaire" href=format!("/web/api/rgpd/conservation/lots/{id}/bordereau.csv") download="bordereau.csv">"Bordereau pour tableur"</a>
            </div>
        </section>
        {annulable.then(|| view! {
            <GesteAvecMotif id="lot-annulation" titre="Annuler cette relecture" ecriture=ecriture
                on_valider=Callback::new(move |motif: String| ecriture.lancer(async move {
                    session::client()
                        .rgpd_cons_annuler(id, &ConservationMotifReq { motif })
                        .await
                        .map(|_| "Relecture annulée.".to_string())
                }))/>
        })}
    }
}

#[component]
fn BoutonEchantillon(
    id: Uuid,
    ecriture: Ecriture,
    echantillon: Echantillon,
    variante: Variante,
    libelle: &'static str,
) -> impl IntoView {
    let ouvrir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let s = session::client().rgpd_cons_echantillon(id).await?;
            echantillon.set(Some((id, s)));
            Ok("Échantillon affiché.".to_string())
        })
    });
    view! {
        <div class="rgpd-carte__actions">
            <Bouton variante=variante en_cours=ecriture.en_cours on_click=ouvrir>{libelle}</Bouton>
        </div>
    }
}

#[component]
fn Objets(
    id: Uuid,
    s: LotEchantillonDto,
    retrait: bool,
    ecriture: Ecriture,
    echantillon: Echantillon,
) -> impl IntoView {
    let titre = format!("Échantillon : {} sur {}", s.objets.len(), s.total);
    view! {
        <section class="classe-section" aria-labelledby="lot-echantillon">
            <h2 id="lot-echantillon">{titre}</h2>
            <ul class="ui-liste">
                {s.objets.into_iter().map(|o| view! {
                    <Objet id=id o=o retrait=retrait ecriture=ecriture echantillon=echantillon/>
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn Objet(
    id: Uuid,
    o: LotObjetDto,
    retrait: bool,
    ecriture: Ecriture,
    echantillon: Echantillon,
) -> impl IntoView {
    let cible = StoredValue::new((o.objet_type.clone(), o.objet_id));
    let titre = format!("Retirer : {}", o.libelle);
    let champ = format!("lot-retrait-{}", o.objet_id);
    let retirer = Callback::new(move |motif: String| {
        ecriture.lancer(async move {
            let (objet_type, objet_id) = cible.get_value();
            let client = session::client();
            client
                .rgpd_cons_retirer(
                    id,
                    &RetirerDuLotReq {
                        objet_type,
                        objet_id,
                        motif,
                    },
                )
                .await?;
            // Le retrait est acquis : un échantillon illisible se redemande par son bouton.
            echantillon.set(client.rgpd_cons_echantillon(id).await.ok().map(|s| (id, s)));
            Ok("Dossier retiré de la relecture.".to_string())
        })
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{o.libelle}</span>
                <span class="ui-liste__detail">{format!("Depuis le {}", le_jour(o.depuis_le))}</span>
                {retrait.then(|| view! {
                    <GesteAvecMotif id=champ titre=titre ecriture=ecriture on_valider=retirer/>
                })}
            </div>
            {o.a_verser.then(|| view! { <Badge libelle="Gardé pour les archives" ton=TonEtat::Ok/> })}
        </li>
    }
}

#[component]
fn Tri(id: Uuid, ecriture: Ecriture, echantillon: Echantillon) -> impl IntoView {
    let critere = RwSignal::new("aucun".to_string());
    let pas = RwSignal::new("10".to_string());
    let initiales = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match corps_tri(
            &critere.get_untracked(),
            &pas.get_untracked(),
            &initiales.get_untracked(),
        ) {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(b) => ecriture.lancer(async move {
                session::client().rgpd_cons_tri(id, &b).await?;
                echantillon.set(None);
                Ok("Choix des archives enregistré.".to_string())
            }),
        }
    };
    let options = CRITERES_TRI
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect::<Vec<_>>();
    view! {
        <section class="classe-section" aria-labelledby="lot-tri">
            <h2 id="lot-tri">"Dossiers gardés pour les archives"</h2>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <Selection id="lot-tri-critere" libelle="Quels dossiers garder" valeur=critere options=options/>
                {move || (critere.get() == "un_sur").then(|| view! {
                    <ChampTexte id="lot-tri-pas" libelle="Un dossier sur" valeur=pas inputmode="numeric"/>
                })}
                {move || (critere.get() == "initiale").then(|| view! {
                    <ChampTexte id="lot-tri-lettres" libelle="Lettres (exemple : B)" valeur=initiales/>
                })}
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                        "Enregistrer ce choix"
                    </Bouton>
                </div>
            </form>
        </section>
    }
}

#[component]
fn Validation(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let secret = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let confirmation = secret.get_untracked();
        if confirmation.is_empty() {
            return ecriture
                .erreur
                .set(Some("Saisissez votre mot de passe.".into()));
        }
        ecriture.lancer(async move {
            session::client()
                .rgpd_cons_valider(id, &ConfirmationReq { confirmation })
                .await?;
            secret.set(String::new());
            Ok("Validation enregistrée.".to_string())
        });
    };
    view! {
        <form class="rgpd-formulaire" novalidate on:submit=envoyer>
            <p>"En validant, vous dites avoir relu ces dossiers."</p>
            <MotDePasse id="lot-valider-secret" champ=secret/>
            <div class="rgpd-carte__actions">
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Valider"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Visa(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let reference = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let service = RwSignal::new(String::new());
    let piece = RwSignal::new(None::<PieceJointeReq>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(reference), Some(service)) = (
            texte_recevable(&reference.get_untracked(), 2, 120),
            texte_recevable(&service.get_untracked(), 2, 200),
        ) else {
            return ecriture
                .erreur
                .set(Some("Donnez la référence du visa et le service.".into()));
        };
        let Some(date) = date_saisie(&date.get_untracked()) else {
            return ecriture.erreur.set(Some("Donnez la date du visa.".into()));
        };
        let Some(piece) = piece.get_untracked() else {
            return ecriture
                .erreur
                .set(Some("Joignez le document du visa.".into()));
        };
        let b = VisaReq {
            reference,
            date,
            service,
            piece,
        };
        ecriture.lancer(async move {
            session::client()
                .rgpd_cons_visa(id, &b)
                .await
                .map(|_| "Visa enregistré.".to_string())
        });
    };
    view! {
        <form class="rgpd-formulaire" novalidate on:submit=envoyer>
            <p>"Envoyez le bordereau au service d'archives. Notez ici son accord."</p>
            <ChampTexte id="lot-visa-reference" libelle="Référence du visa" valeur=reference requis=true/>
            <ChampTexte id="lot-visa-date" libelle="Date du visa" valeur=date genre="date" requis=true/>
            <ChampTexte id="lot-visa-service" libelle="Service d'archives" valeur=service requis=true/>
            <ChampPiece id="lot-visa-piece" libelle="Document du visa (PDF ou image)" piece=piece/>
            <div class="rgpd-carte__actions">
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer le visa"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Execution(l: LotDto, ecriture: Ecriture) -> impl IntoView {
    let id = l.id;
    let compris = RwSignal::new(false);
    let secret = RwSignal::new(String::new());
    let phrase = phrase_execution(&l);
    let bouton = match l.sort.as_str() {
        "destruction" | "tri" => "Supprimer définitivement",
        "anonymisation" => "Rendre anonymes définitivement",
        _ => "Exécuter définitivement",
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if !compris.get_untracked() {
            return ecriture.erreur.set(Some(
                "Cochez la case pour confirmer que c'est définitif.".into(),
            ));
        }
        let confirmation = secret.get_untracked();
        if confirmation.is_empty() {
            return ecriture
                .erreur
                .set(Some("Saisissez votre mot de passe.".into()));
        }
        ecriture.lancer_unique(
            "La réponse s'est perdue. Regardez l'état ci-dessous avant de recommencer.",
            async move {
                session::client()
                    .rgpd_cons_executer(id, &ConfirmationReq { confirmation })
                    .await?;
                secret.set(String::new());
                Ok("Exécution lancée.".to_string())
            },
        );
    };
    view! {
        <form class="rgpd-formulaire" novalidate on:submit=envoyer>
            <Alerte niveau=Niveau::Avertissement titre=phrase>
                <p>"C'est définitif. Personne ne pourra revenir en arrière."</p>
            </Alerte>
            <Case id="lot-compris" libelle="J'ai compris que c'est définitif." coche=compris/>
            <MotDePasse id="lot-executer-secret" champ=secret/>
            <div class="rgpd-carte__actions">
                <Bouton soumettre=true variante=Variante::Danger en_cours=ecriture.en_cours>{bouton}</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Resultat(l: LotDto) -> impl IntoView {
    let id = l.id;
    view! {
        {l.resultat.map(|r| {
            let controle = match r.restants {
                None => "Le contrôle du lendemain n'a pas encore eu lieu.".to_string(),
                Some(0) => "Contrôle du lendemain : il ne reste rien.".to_string(),
                Some(n) => format!("Contrôle du lendemain : il reste des données pour {n} dossier(s)."),
            };
            view! {
                <p>{format!("Exécutée le {}.", date_heure_phrase(r.execute_le))}</p>
                <ul>
                    <li>{format!("Supprimés : {}", r.detruits)}</li>
                    <li>{format!("Rendus anonymes : {}", r.anonymises)}</li>
                    <li>{format!("Remis aux archives : {}", r.verses)}</li>
                    <li>{format!("Non traités : {}", r.refuses)}</li>
                </ul>
                <p>{controle}</p>
            }
        })}
        <div class="rgpd-carte__actions">
            <a class="ui-btn ui-btn--primaire" href=format!("/web/api/rgpd/conservation/lots/{id}/certificat.pdf") download="certificat.pdf">"Certificat en PDF"</a>
        </div>
    }
}

#[component]
fn Versement(id: Uuid, gardes: i64, ecriture: Ecriture) -> impl IntoView {
    let service = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(service) = texte_recevable(&service.get_untracked(), 2, 200) else {
            return ecriture
                .erreur
                .set(Some("Donnez le nom du service d'archives.".into()));
        };
        let b = PreparerVersementReq {
            lot_id: Some(id),
            annee_id: None,
            service,
        };
        ecriture.lancer(async move {
            session::client()
                .rgpd_archives_preparer(&b)
                .await
                .map(|_| "Versement préparé.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="lot-versement">
            <h2 id="lot-versement">{format!("À remettre aux archives : {gardes}")}</h2>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <ChampTexte id="lot-versement-service" libelle="Service d'archives" valeur=service/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                        "Préparer le versement"
                    </Bouton>
                </div>
            </form>
            <p><a href="/web/rgpd/archives">"Voir les versements"</a></p>
        </section>
    }
}
