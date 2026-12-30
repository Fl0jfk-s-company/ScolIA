//! Examens (socle 38, EX14 et EX15) : certifications et cérémonie de remise.
//!
//! - `/web/examens/certifications-passages` (personnel, droit `examens.session_gerer`) : passages Pix, ASSR, ASNS, PSC1 ;
//!   saisie, annulation avec motif. Un passage ne se réécrit jamais.
//! - `/web/examens/mes-certifications` (élève et responsables) : résultats et attestations disponibles, jamais ceux d'un autre.
//! - `/web/examens/ceremonies` (personnel) : cérémonies, invités, convocation, liste imprimable (les élèves opposés ou sans
//!   accord n'y figurent pas, seul leur nombre est rendu).
//! - `/web/examens/mes-invitations` (élève et responsables) : accord de publication (mineur), opposition au droit à l'image,
//!   réponse de présence.
//!
//! Routes serveur : `ent-api/src/examens_ex14.rs` et `examens_ex15.rs`. Le serveur décide de tout ; l'écran ne montre un
//! bouton que si la règle d'âge l'autorise (`modele::actions_invitation`) et traduit les refus. Aucun lien public n'existe.

pub mod modele;

use ent_web_api::{Enfant, Moi};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::choix_enfant::{enfant_choisi, ChoixEnfant};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};
use modele::{
    actions_invitation, controle_motif, libelle_etat_ceremonie, libelle_presence, libelle_resultat,
    options_resultat, ton_etat_ceremonie, ton_resultat, transitions, trier_ceremonies,
    valider_ceremonie, valider_passage,
};

/// Garde « personnel » : le serveur décide du droit ; un refus est dit à l'écran.
#[component]
fn GardePersonnel(
    titre: &'static str,
    sous_titre: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        {move || match ctx.moi.get() {
            None => view! {
                <EnTetePage titre=titre.to_string()/>
                <Squelette lignes=4 libelle="Chargement…"/>
            }.into_any(),
            Some(Err(e)) => view! {
                <EnTetePage titre=titre.to_string()/>
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/>
            }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! {
                <EnTetePage titre=titre.to_string()/>
                <AccesRefuse message="Cet écran est réservé au personnel de l'établissement."/>
            }.into_any(),
            Some(Ok(_)) => view! {
                <EnTetePage titre=titre.to_string() sous_titre=sous_titre.to_string()/>
                {children()}
            }.into_any(),
        }}
    }
}

/// Garde « famille ou élève » : rend `contenu` avec l'élève concerné (un enfant choisi, ou l'élève lui-même).
#[component]
pub(crate) fn GardeFamille<F, V>(
    titre: &'static str,
    sous_titre: &'static str,
    contenu: F,
) -> impl IntoView
where
    F: Fn(Signal<Option<Uuid>>, bool) -> V + Copy + Send + Sync + 'static,
    V: IntoView + 'static,
{
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <EnTetePage titre=titre.to_string() sous_titre=sous_titre.to_string()/>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => {
                let d = droits.get();
                if d.portail_famille {
                    view! { <FamilleEnfants contenu=contenu/> }.into_any()
                } else if d.mes_absences {
                    view! { <VueEleve moi=moi contenu=contenu/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn FamilleEnfants<F, V>(contenu: F) -> impl IntoView
where
    F: Fn(Signal<Option<Uuid>>, bool) -> V + Copy + Send + Sync + 'static,
    V: IntoView + 'static,
{
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant rattaché" message="Aucun enfant n'est lié à votre compte. Contactez le secrétariat de l'établissement."/>
            }.into_any(),
            Some(Ok(l)) => view! { <EnfantsChoisis enfants=l contenu=contenu/> }.into_any(),
        }}
    }
}

#[component]
fn EnfantsChoisis<F, V>(enfants: Vec<Enfant>, contenu: F) -> impl IntoView
where
    F: Fn(Signal<Option<Uuid>>, bool) -> V + Copy + Send + Sync + 'static,
    V: IntoView + 'static,
{
    let liste = StoredValue::new(enfants.clone());
    let choisi = RwSignal::new(
        enfant_choisi(&enfants, None)
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let eleve = Signal::derive(move || {
        let demande = choisi.get().parse::<Uuid>().ok();
        liste.with_value(|l| enfant_choisi(l, demande))
    });
    view! {
        <ChoixEnfant enfants=enfants choisi=choisi/>
        {contenu(eleve, false)}
    }
}

#[component]
fn VueEleve<F, V>(moi: Moi, contenu: F) -> impl IntoView
where
    F: Fn(Signal<Option<Uuid>>, bool) -> V + Copy + Send + Sync + 'static,
    V: IntoView + 'static,
{
    match moi.eleve_id {
        Some(id) => contenu(Signal::derive(move || Some(id)), true).into_any(),
        None => view! {
            <EtatVide titre="Compte non lié à une fiche élève" message="Ces informations ne peuvent pas être affichées. Contactez le secrétariat."/>
        }
        .into_any(),
    }
}

// ── EX14 : certifications, gestion ─────────────────────────────────────────────────────────────
#[component]
pub fn PageCertificationsGestion() -> impl IntoView {
    view! {
        <Title text="Certifications"/>
        <GardePersonnel titre="Certifications" sous_titre="Pix, ASSR, ASNS, PSC1 : passages et résultats des élèves.">
            <ContenuCertifications/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuCertifications() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let referentiel =
        LocalResource::new(|| async { session::client().examens_certifications_ref().await });
    let passages = LocalResource::new(move || {
        version.get();
        async { session::client().examens_passages(None, None).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match referentiel.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du référentiel…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiel.refetch())/> }.into_any(),
            Some(Ok(r)) => {
                let options: Vec<(String, String)> = r.iter().filter(|c| !c.archive).map(|c| (c.id.to_string(), c.libelle.clone())).collect();
                if options.is_empty() {
                    view! {
                        <Alerte niveau=Niveau::Info titre="Aucune certification n'est définie. La direction les charge dans « Règles et référentiels »."/>
                    }.into_any()
                } else {
                    view! { <FormulairePassage options=options ecriture=ecriture/> }.into_any()
                }
            }
        }}
        {move || match passages.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des passages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| passages.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun passage" message="Aucun passage de certification n'est enregistré."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ListePassages passages=l ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn FormulairePassage(options: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let certification = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let date = RwSignal::new(String::new());
    let resultat = RwSignal::new("reussi".to_string());
    let niveau = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_passage(
            &certification.get_untracked(),
            eleve.get_untracked().map(|e| e.0),
            &date.get_untracked(),
            &resultat.get_untracked(),
            &niveau.get_untracked(),
        ) {
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .examens_passage_enregistrer(&n)
                        .await
                        .map(|_| "Passage enregistré.".to_string())
                });
                eleve.set(None);
                niveau.set(String::new());
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    let options_cert = options;
    view! {
        <section aria-labelledby="exa-passage-titre">
            <h2 id="exa-passage-titre">"Enregistrer un passage"</h2>
            <form on:submit=soumettre novalidate=true>
                <Selection id="exa-passage-cert" libelle="Certification" valeur=certification options=options_cert requis=true/>
                {move || match eleve.get() {
                    Some((_, nom)) => view! {
                        <p>{format!("Élève : {nom} ")}
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleve.set(None))>"Changer"</Bouton>
                        </p>
                    }.into_any(),
                    None => view! {
                        <RechercheEleve id="exa-passage-eleve" libelle="Élève" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <ChampTexte id="exa-passage-date" libelle="Date du passage" valeur=date genre="date" requis=true/>
                <Selection id="exa-passage-resultat" libelle="Résultat" valeur=resultat options=options_resultat() requis=true/>
                <ChampTexte id="exa-passage-niveau" libelle="Niveau (facultatif)" valeur=niveau/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn ListePassages(passages: Vec<ent_web_api::PassageDto>, ecriture: Ecriture) -> impl IntoView {
    let annulant = RwSignal::new(None::<Uuid>);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="exa-passages-titre">
            <h2 id="exa-passages-titre">"Passages enregistrés"</h2>
            <ul class="jvs-liste">
                {passages.into_iter().map(|p| {
                    let id = p.id;
                    let annule = p.annule;
                    view! {
                        <li class="jvs-ligne">
                            <h3>{p.certification.clone()}</h3>
                            <Badge libelle=libelle_resultat(&p.resultat) ton=ton_resultat(&p.resultat)/>
                            {annule.then(|| view! { <Badge libelle="Annulé" ton=TonEtat::Mal/> })}
                            <p>{format!("Passé le {}", date_longue(p.passe_le))}{p.niveau.clone().map(|n| format!(" · niveau {n}"))}</p>
                            {p.attestation_version.map(|v| view! { <p class="texte-attenue">{format!("Attestation, version {v}")}</p> })}
                            {(!annule && p.resultat == "reussi").then(|| view! { <Attestation passage=id ecriture=ecriture/> })}
                            {(!annule).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { motif.set(String::new()); erreur.set(None); annulant.set(Some(id)); })>"Annuler ce passage"</Bouton>
                            })}
                            {move || (annulant.get() == Some(id)).then(|| view! {
                                <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                                    ev.prevent_default();
                                    match controle_motif(&motif.get_untracked()) {
                                        Ok(m) => {
                                            erreur.set(None);
                                            annulant.set(None);
                                            ecriture.lancer(async move {
                                                session::client().examens_passage_annuler(id, &m).await.map(|()| "Passage annulé.".to_string())
                                            });
                                        }
                                        Err(m) => erreur.set(Some(m)),
                                    }
                                }>
                                    <ChampTexte id=format!("exa-annul-{id}") libelle="Motif de l'annulation" valeur=motif requis=true erreur=erreur
                                        aide="Le motif est conservé dans l'historique ; le passage n'est jamais supprimé."/>
                                    <Bouton variante=Variante::Danger soumettre=true>"Confirmer l'annulation"</Bouton>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annulant.set(None))>"Retour"</Bouton>
                                </form>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

/// Enregistre l'attestation d'une réussite : référence du PDF et son empreinte.
#[component]
fn Attestation(passage: Uuid, ecriture: Ecriture) -> impl IntoView {
    let reference = RwSignal::new(String::new());
    let empreinte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let r = reference.get_untracked().trim().to_string();
        let e = empreinte.get_untracked().trim().to_lowercase();
        if r.is_empty() || e.len() != 64 || !e.bytes().all(|b| b.is_ascii_hexdigit()) {
            return erreur.set(Some(
                "Indiquez la référence du PDF et son empreinte SHA-256 (64 caractères).".into(),
            ));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .examens_attestation(passage, &r, &e)
                .await?;
            Ok("Attestation enregistrée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Enregistrer une attestation"</summary>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("exa-att-r-{passage}") libelle="Référence du PDF" valeur=reference requis=true/>
                <ChampTexte id=format!("exa-att-e-{passage}") libelle="Empreinte SHA-256" valeur=empreinte requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
        </details>
    }
}

// ── EX14 : certifications, famille et élève ────────────────────────────────────────────────────
#[component]
pub fn PageMesCertifications() -> impl IntoView {
    view! {
        <Title text="Mes certifications"/>
        <GardeFamille titre="Mes certifications" sous_titre="Les résultats de Pix, ASSR, ASNS et PSC1." contenu=|e, _| view! { <ListeMesCertifications eleve=e/> }/>
    }
}

#[component]
fn ListeMesCertifications(eleve: Signal<Option<Uuid>>) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some(e) => session::client()
                    .examens_mes_certifications(e)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        {move || match donnees.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement des certifications…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucune certification" message="Aucun passage de certification n'est enregistré pour le moment."/>
            }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|p| view! {
                        <li class="jvs-ligne">
                            <h2>{p.certification.clone()}</h2>
                            <Badge libelle=libelle_resultat(&p.resultat) ton=ton_resultat(&p.resultat)/>
                            <p>{format!("Passé le {}", date_longue(p.passe_le))}{p.niveau.clone().map(|n| format!(" · niveau {n}"))}</p>
                            {p.attestation_le.map(|d| view! { <p>{format!("Attestation disponible depuis le {}", date_heure_paris(d))}</p> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

// ── EX15 : cérémonie, gestion ──────────────────────────────────────────────────────────────────
#[component]
pub fn PageCeremonies() -> impl IntoView {
    view! {
        <Title text="Cérémonie de remise"/>
        <GardePersonnel titre="Cérémonie de remise" sous_titre="Cérémonies, invités et liste imprimable respectant les oppositions.">
            <ContenuCeremonies/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuCeremonies() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().examens_ceremonies().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <FormulaireCeremonie ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des cérémonies…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune cérémonie" message="Créez une cérémonie pour inviter les élèves."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {trier_ceremonies(&l).into_iter().map(|c| view! { <LigneCeremonie c=c ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn FormulaireCeremonie(ecriture: Ecriture) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("18:00".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_ceremonie(
            &titre.get_untracked(),
            &lieu.get_untracked(),
            &jour.get_untracked(),
            &heure.get_untracked(),
        ) {
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .examens_ceremonie_creer(&n)
                        .await
                        .map(|_| "Cérémonie créée.".to_string())
                });
                titre.set(String::new());
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    view! {
        <section aria-labelledby="exa-cer-nouvelle">
            <h2 id="exa-cer-nouvelle">"Créer une cérémonie"</h2>
            <form on:submit=soumettre novalidate=true>
                <ChampTexte id="exa-cer-titre" libelle="Titre" valeur=titre requis=true/>
                <ChampTexte id="exa-cer-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
                <ChampTexte id="exa-cer-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id="exa-cer-heure" libelle="Heure (heure de Paris)" valeur=heure genre="time" requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn LigneCeremonie(c: ent_web_api::CeremonieDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let etat = c.etat.clone();
    let liste = RwSignal::new(None::<Result<ent_web_api::ListeImprimableDto, String>>);
    let ajout = RwSignal::new(false);
    let laureats_code = RwSignal::new("dnb".to_string());
    let laureats_session = RwSignal::new(String::new());
    let reponses = RwSignal::new(None::<Result<ent_web_api::ReponsesCeremonie, String>>);
    let ouvert_invites = !matches!(etat.as_str(), "tenue" | "annulee");
    view! {
        <li class="jvs-ligne">
            <h3>{c.titre.clone()}</h3>
            <Badge libelle=libelle_etat_ceremonie(&etat) ton=ton_etat_ceremonie(&etat)/>
            <p>{date_heure_paris(c.a_lieu_le)}{c.lieu.clone().map(|l| format!(" · {l}"))}</p>
            <p class="texte-attenue">{format!("{} invité(s)", c.invites)}</p>
            {transitions(&etat).into_iter().map(|(vers, libelle)| view! {
                <Bouton
                    variante=if vers == "annulee" { Variante::Danger } else { Variante::Primaire }
                    desactive=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().examens_ceremonie_etat(id, vers).await.map(|()| "Cérémonie mise à jour.".to_string())
                    }))
                >{libelle}</Bouton>
            }).collect_view()}
            {ouvert_invites.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ajout.update(|a| *a = !*a))>"Inviter un élève"</Bouton>
            })}
            {ouvert_invites.then(|| view! {
                <form class="exa-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let (code, session_lib) = (laureats_code.get_untracked().trim().to_lowercase(), laureats_session.get_untracked());
                    ecriture.lancer(async move {
                        session::client().examens_ceremonie_inviter_laureats(id, &code, &session_lib).await.map(|n| format!("{n} lauréat(s) invité(s)."))
                    });
                }>
                    <ChampTexte id=format!("exa-cer-lau-c-{id}") libelle="Examen des lauréats (dnb, bac…)" valeur=laureats_code requis=true/>
                    <ChampTexte id=format!("exa-cer-lau-s-{id}") libelle="Session (telle qu'aux résultats)" valeur=laureats_session requis=true/>
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Inviter tous les lauréats"</Bouton>
                </form>
            })}
            {move || ajout.get().then(|| view! {
                <RechercheEleve id=format!("exa-cer-inv-{id}") libelle="Élève à inviter"
                    on_choisir=Callback::new(move |(eleve, nom): (Uuid, String)| {
                        ecriture.lancer(async move {
                            session::client().examens_ceremonie_inviter(id, &[eleve]).await.map(|n| if n == 0 { format!("{nom} est déjà invité.") } else { format!("{nom} est invité.") })
                        });
                    })/>
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                leptos::task::spawn_local(async move {
                    let r = session::client().examens_ceremonie_reponses(id).await.map_err(crate::noyau::ecriture::message_echec);
                    reponses.set(Some(r));
                });
            })>"Voir les réponses"</Bouton>
            {move || reponses.get().map(|r| match r {
                Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                Ok(r) => view! {
                    <ul>
                        <li>{format!("{} présence(s) confirmée(s), {} absence(s) annoncée(s), {} sans réponse (sur {} invités).", r.confirmees, r.declinees, r.attendues, r.invites)}</li>
                        <li>{format!("{} accord(s) de responsable manquant(s), {} opposition(s) au droit à l'image.", r.accords_manquants, r.oppositions)}</li>
                    </ul>
                }.into_any(),
            })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                leptos::task::spawn_local(async move {
                    let r = session::client().examens_ceremonie_liste(id).await.map_err(crate::noyau::ecriture::message_echec);
                    liste.set(Some(r));
                });
            })>"Afficher la liste imprimable"</Bouton>
            {move || liste.get().map(|r| match r {
                Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                Ok(l) => view! {
                    <div class="exa-liste-imprimable">
                        <h4>{format!("Liste : {}", l.titre)}</h4>
                        <ol>{l.lignes.iter().map(|x| view! { <li>{format!("{} {}", x.prenom, x.nom)}</li> }).collect_view()}</ol>
                        <p class="texte-attenue">{format!("{} élève(s) non listé(s) (opposition ou accord du responsable manquant).", l.non_listes)}</p>
                    </div>
                }.into_any(),
            })}
        </li>
    }
}

// ── EX15 : invitations, famille et élève ───────────────────────────────────────────────────────
#[component]
pub fn PageMesInvitations() -> impl IntoView {
    view! {
        <Title text="Cérémonie de remise"/>
        <GardeFamille titre="Cérémonie de remise" sous_titre="Votre invitation, l'accord de publication et le droit à l'image."
            contenu=|e, est_eleve| view! { <ListeInvitations eleve=e est_eleve=est_eleve/> }/>
    }
}

#[component]
fn ListeInvitations(eleve: Signal<Option<Uuid>>, est_eleve: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        version.get();
        let e = eleve.get();
        async move {
            match e {
                Some(e) => session::client()
                    .examens_mes_invitations(e)
                    .await
                    .map(|l| Some((e, l))),
                None => Ok(None),
            }
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement des invitations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(Some((_, l)))) if l.is_empty() => view! {
                <EtatVide titre="Aucune invitation" message="Aucune cérémonie n'est ouverte pour le moment."/>
            }.into_any(),
            Some(Ok(Some((e, l)))) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|i| view! { <LigneInvitation i=i eleve=e est_eleve=est_eleve ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneInvitation(
    i: ent_web_api::MonInvitationDto,
    eleve: Uuid,
    est_eleve: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = i.ceremonie_id;
    let a = actions_invitation(&i, est_eleve);
    let accord = i.accord_responsable;
    let opposition = i.opposition;
    view! {
        <li class="jvs-ligne">
            <h2>{i.titre.clone()}</h2>
            <Badge libelle=libelle_etat_ceremonie(&i.etat) ton=ton_etat_ceremonie(&i.etat)/>
            <p>{date_heure_paris(i.a_lieu_le)}{i.lieu.clone().map(|l| format!(" · {l}"))}</p>
            <p>{libelle_presence(&i.presence)}</p>
            {a.presence.then(|| view! {
                <Bouton desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().examens_ceremonie_presence(id, eleve, "confirmee").await.map(|()| "Présence confirmée.".to_string())
                }))>"Je serai présent"</Bouton>
                <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().examens_ceremonie_presence(id, eleve, "declinee").await.map(|()| "Réponse enregistrée.".to_string())
                }))>"Je ne viendrai pas"</Bouton>
            })}
            <h3>"Publication et droit à l'image"</h3>
            <p class="texte-attenue">"Sans accord, un mineur ne figure sur aucune liste publiée ; une opposition exclut l'élève de toute liste et de toute photo publiée."</p>
            {if i.majeur {
                None
            } else {
                Some(view! { <p>{if accord { "Accord du responsable donné." } else { "Accord du responsable non donné." }}</p> })
            }}
            {a.accord.then(|| view! {
                <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().examens_ceremonie_accord(id, eleve, !accord).await.map(|()| "Accord mis à jour.".to_string())
                }))>{if accord { "Retirer l'accord" } else { "Donner l'accord" }}</Bouton>
            })}
            <p>{if opposition { "Une opposition est déposée." } else { "Aucune opposition déposée." }}</p>
            {a.opposition.then(|| view! {
                <Bouton variante=Variante::Secondaire desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().examens_ceremonie_opposition(id, eleve, !opposition).await.map(|()| "Opposition mise à jour.".to_string())
                }))>{if opposition { "Lever l'opposition" } else { "M'opposer à la publication" }}</Bouton>
            })}
        </li>
    }
}

// ── Demandes d'aménagement d'examen (EXA-200 à 205) ────────────────────────────────────────────

#[component]
pub fn PageCampagnes() -> impl IntoView {
    view! {
        <Title text="Demandes d'aménagement"/>
        <GardePersonnel titre="Demandes d'aménagement d'examen" sous_titre="Campagne de l'année : élèves concernés, information des familles, demandes déposées.">
            <ContenuCampagnes/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuCampagnes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let campagnes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().examens_campagnes().await }
    });
    let code = RwSignal::new("dnb".to_string());
    let libelle = RwSignal::new(String::new());
    let limite = RwSignal::new(String::new());
    let consignes = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(date) = limite.get_untracked().parse::<chrono::NaiveDate>() else {
            erreur.set(Some("Indiquez la date limite de dépôt.".to_string()));
            return;
        };
        erreur.set(None);
        let (c, l, co) = (
            code.get_untracked(),
            libelle.get_untracked(),
            consignes.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client().examens_campagne_ouvrir(&c, &l, date, &co).await?;
            Ok("Campagne ouverte : les élèves avec PAP, dossier MDPH ou décision passée sont proposés.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form class="exa-formulaire" novalidate=true on:submit=ouvrir>
            <ChampTexte id="exa-camp-code" libelle="Examen (dnb, bac…)" valeur=code requis=true/>
            <ChampTexte id="exa-camp-lib" libelle="Titre" valeur=libelle requis=true/>
            <ChampTexte id="exa-camp-date" libelle="Date limite de dépôt" valeur=limite genre="date" requis=true/>
            <ChampTexte id="exa-camp-cons" libelle="Consignes aux familles (facultatif)" valeur=consignes/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Ouvrir la campagne"</Bouton>
        </form>
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des campagnes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagnes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Ouvrez la première campagne ci-dessus."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|c| view! { <LigneCampagne c=c ecriture=ecriture version=version/> }).collect_view()}</ul>
            }.into_any(),
        }}
        <BilanMesures/>
    }
}

/// EXA-214 : combien de candidats ont eu chaque mesure, session par session.
#[component]
fn BilanMesures() -> impl IntoView {
    let session_choisie = RwSignal::new(String::new());
    let sessions = LocalResource::new(|| async { session::client().examens_sessions(None).await });
    let bilan = LocalResource::new(move || {
        let id = Uuid::parse_str(&session_choisie.get()).ok();
        async move {
            match id {
                Some(id) => session::client().examens_bilan_mesures(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <h2>"Mesures servies par session"</h2>
        {move || match sessions.get() {
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir une session…".to_string())];
                options.extend(l.iter().map(|s| (s.id.to_string(), s.titre.clone())));
                view! { <Selection id="exa-bilan-session" libelle="Session" valeur=session_choisie options=options/> }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sessions.refetch())/> }.into_any(),
            None => view! { <Squelette lignes=1 libelle="Chargement des sessions…"/> }.into_any(),
        }}
        {move || match bilan.get() {
            Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune mesure appliquée sur cette session."</p> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul>{l.into_iter().map(|m| view! { <li>{format!("{} : {} candidat(s)", m.code.replace('_', " "), m.candidats)}</li> }).collect_view()}</ul>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn LigneCampagne(
    c: ent_web_api::CampagneDto,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = c.id;
    let ouvert = RwSignal::new(false);
    let eleves = LocalResource::new(move || {
        let _ = version.get();
        let voir = ouvert.get();
        async move {
            if voir {
                session::client()
                    .examens_campagne_eleves(id)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <li class="jvs-ligne">
            <h3>{format!("{} ({})", c.libelle, c.examen_code)}</h3>
            <p>{format!("Date limite : {}. {} élève(s) visé(s), {} informé(s), {} demande(s) déposée(s).", date_longue(c.date_limite), c.vises, c.informes, c.deposes)}</p>
            <Bouton desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().examens_campagne_informer(id).await.map(|n| format!("{n} élève(s) et leurs responsables informés."))
            }))>"Informer ceux qui ne l'ont pas été"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Voir les élèves"</Bouton>
            {move || ouvert.get().then(|| view! {
                <RechercheEleve id=format!("exa-camp-aj-{id}") libelle="Ajouter un élève signalé"
                    on_choisir=Callback::new(move |(eleve, nom): (Uuid, String)| {
                        ecriture.lancer(async move {
                            session::client().examens_campagne_ajouter(id, eleve).await.map(|()| format!("{nom} est ajouté."))
                        });
                    })/>
            })}
            {move || match eleves.get() {
                Some(Ok(Some(l))) => view! {
                    <ul>{l.into_iter().map(|e| {
                        let eleve = e.eleve_id;
                        let etat = match (e.depose_le, e.informe_le) {
                            (Some(d), _) => format!("demande déposée le {}", date_longue(d)),
                            (None, Some(_)) => "informé, rien de déclaré".to_string(),
                            (None, None) => "pas encore informé".to_string(),
                        };
                        view! {
                            <li>
                                {format!("{} {} : {etat}", e.prenom, e.nom)}
                                {e.informe_le.is_none().then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().examens_campagne_retirer(id, eleve).await.map(|()| "Élève retiré de la campagne.".to_string())
                                    }))>"Retirer"</Bouton>
                                })}
                                {e.depose_le.is_none().then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().examens_campagne_deposer(id, eleve).await.map(|()| "Dépôt enregistré.".to_string())
                                    }))>"Noter la demande déposée"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </li>
    }
}

#[component]
pub fn PageMesDemandes() -> impl IntoView {
    view! {
        <Title text="Aménagements d'examen"/>
        <GardeFamille titre="Aménagements d'examen" sous_titre="La procédure, la date limite et votre déclaration de dépôt."
            contenu=|e, _| view! { <ListeDemandes eleve=e/> }/>
    }
}

#[component]
fn ListeDemandes(eleve: Signal<Option<Uuid>>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let demandes = LocalResource::new(move || {
        let _ = version.get();
        let e = eleve.get();
        async move {
            match e {
                Some(e) => session::client()
                    .examens_mes_demandes(e)
                    .await
                    .map(|l| Some((e, l))),
                None => Ok(None),
            }
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(Some((e, l)))) if !l.is_empty() => view! {
                <ul class="jvs-liste">{l.into_iter().map(|d| { let id = d.campagne_id; view! {
                    <li class="jvs-ligne">
                        <h3>{d.libelle.clone()}</h3>
                        <p>{format!("Date limite de dépôt : {}", date_longue(d.date_limite))}</p>
                        {d.consignes.clone().map(|c| view! { <p>{c}</p> })}
                        {match d.depose_le {
                            Some(j) => view! { <p>{format!("Demande déclarée déposée le {}.", date_longue(j))}</p> }.into_any(),
                            None => view! {
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().examens_campagne_deposer(id, e).await.map(|()| "Merci, c'est noté.".to_string())
                                }))>"J'ai déposé la demande"</Bouton>
                            }.into_any(),
                        }}
                    </li>
                }}).collect_view()}</ul>
            }.into_any(),
            _ => view! { <EtatVide titre="Rien pour le moment" message="Aucune campagne ne vous concerne."/> }.into_any(),
        }}
    }
}
