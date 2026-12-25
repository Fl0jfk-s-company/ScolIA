//! Lot PBA3-b : pilotage (tuiles), classes et candidats, bénéfices, crédits et attestations, contrôle des stages, pondération.

use chrono::NaiveDate;
use ent_web_api::{depot_fichier, ApiError, CreditBts, ReferencesPostbac};
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::bts::{libelle_mode, libelle_voie};
use crate::modules::cahier::fichiers::{lire_fichier_choisi, FichierChoisi, Lecture};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

/// Centièmes affichés à la française (« 12,50 »).
pub(crate) fn centiemes(n: i64) -> String {
    format!("{},{:02}", n / 100, n % 100)
}

/// Note saisie (« 12 », « 12,5 ») en centièmes, entre 0 et 20.
pub(crate) fn note_centiemes(s: &str) -> Option<i32> {
    let s = s.trim().replace(',', ".");
    let n: f64 = s.parse().ok()?;
    let c = (n * 100.0).round() as i32;
    (0..=2000).contains(&c).then_some(c)
}

/// Semaines en dixièmes (« 4,5 »).
pub(crate) fn semaines(dixiemes: i64) -> String {
    format!("{},{}", dixiemes / 10, dixiemes % 10)
}

#[component]
pub fn ChampPiece(
    id: &'static str,
    libelle: &'static str,
    fichier: RwSignal<Option<FichierChoisi>>,
) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let erreur = RwSignal::new(None::<String>);
    let choisir = move |_| {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    erreur.set(Some(m));
                }
                Lecture::Aucun => fichier.set(None),
            }
        });
    };
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=id>{libelle}</label>
            <input id=id class="ui-champ__controle" type="file" accept=".pdf,image/jpeg,image/png" node_ref=champ on:change=choisir/>
            <p class="ui-champ__aide">"PDF, JPEG ou PNG, 5 Mo au plus."</p>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
        </div>
    }
}

/// Envoie le fichier choisi et renvoie l'identifiant de la pièce.
pub(crate) async fn deposer(f: &FichierChoisi) -> Result<Uuid, ApiError> {
    session::client()
        .bts_deposer_piece(&depot_fichier(&f.nom, &f.mime, &f.octets))
        .await
}

#[component]
pub fn Pilotage() -> impl IntoView {
    let tableau = LocalResource::new(|| async move { session::client().bts_tableau().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    let jours = RwSignal::new(String::new());
    let regler = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(j) = jours.get_untracked().trim().parse::<i64>() else {
            return;
        };
        ecr.lancer(async move {
            session::client().bts_regler_alerte(j).await?;
            Ok("Alerte réglée.".to_string())
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="bts-pil">
            <h2 id="bts-pil" class="vs-section-titre">"À suivre"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du tableau…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(t)) => {
                    let lignes = [
                        ("Référentiels en brouillon", t.referentiels_brouillon),
                        ("Candidats sans mode d'épreuve", t.candidats_sans_mode),
                        ("Situations de CCF dans les 30 jours", t.ccf_a_30_jours),
                        ("Habilitations qui expirent bientôt", t.habilitations_a_echeance),
                        ("Bénéfices à décider", t.benefices_non_decides),
                        ("Attestations à délivrer", t.attestations_a_delivrer),
                        ("Étudiants sous le minimum de stage", t.stages_sous_minimum),
                    ];
                    let n = t.candidats_actifs;
                    let alerte = t.alerte_habilitation_jours;
                    view! {
                        <p>{format!("{n} candidat(s) actif(s).")}</p>
                        <ul>{lignes.into_iter().map(|(l, v)| view! { <li>{format!("{l} : {v}")}</li> }).collect_view()}</ul>
                        <details>
                            <summary>{format!("Alerte d'échéance des habilitations : {alerte} jours avant")}</summary>
                            <form class="fgc-formulaire" on:submit=regler novalidate=true>
                                <ChampTexte id="bts-alerte" libelle="Nombre de jours (30 à 730)" valeur=jours/>
                                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Régler"</Bouton></div>
                            </form>
                        </details>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Rattacher une classe au référentiel, puis créer ses candidats avec aperçu.
#[component]
pub fn RattachementClasses(unite: Uuid, refs: ReferencesPostbac) -> impl IntoView {
    let annee = refs.annee_courante_id;
    let choix = LocalResource::new(move || async move {
        let c = session::client();
        let classes = c.classes(crate::noyau::temps::aujourdhui()).await?;
        let referentiels = c.bts_referentiels(unite).await?;
        let rattachees = c.bts_classes(unite).await?;
        Ok::<_, ApiError>((classes, referentiels, rattachees))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| choix.refetch()));
    let classe = RwSignal::new(String::new());
    let referentiel = RwSignal::new(String::new());
    let niveau = RwSignal::new("1".to_string());
    let classe_bts = RwSignal::new(String::new());
    let session_examen = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<String>);
    let rattacher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(a), Ok(c), Ok(r), Ok(n)) = (
            annee,
            classe.get_untracked().parse::<Uuid>(),
            referentiel.get_untracked().parse::<Uuid>(),
            niveau.get_untracked().parse::<i16>(),
        ) else {
            return;
        };
        ecr.lancer(async move {
            session::client()
                .bts_rattacher_classe(unite, a, c, n, r)
                .await?;
            Ok("Classe rattachée.".to_string())
        });
    };
    let candidats = move |appliquer: bool| {
        let (Ok(c), Ok(s)) = (
            classe_bts.get_untracked().parse::<Uuid>(),
            session_examen.get_untracked().trim().parse::<i16>(),
        ) else {
            ecr.erreur.set(Some(
                "Choisissez la classe et la session (année).".to_string(),
            ));
            return;
        };
        ecr.lancer(async move {
            let l = session::client()
                .bts_candidats_classe(c, s, appliquer)
                .await?;
            let nouveaux = l.iter().filter(|e| !e.deja_candidat).count();
            let apprentis = l
                .iter()
                .filter(|e| !e.deja_candidat && e.voie == "apprentissage")
                .count();
            if appliquer {
                apercu.set(None);
                Ok(format!("{nouveaux} candidat(s) créé(s)."))
            } else {
                apercu.set(Some(format!(
                    "{} étudiant(s), dont {nouveaux} à inscrire ({apprentis} en {}).",
                    l.len(),
                    libelle_voie("apprentissage")
                )));
                Ok("Aperçu prêt.".to_string())
            }
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="bts-rat">
            <h2 id="bts-rat" class="vs-section-titre">"Rattacher une classe et inscrire les candidats"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match choix.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/> }.into_any(),
                Some(Ok((classes, referentiels, rattachees))) => {
                    let mut oc = vec![(String::new(), "Choisir une classe…".to_string())];
                    oc.extend(classes.iter().filter(|c| Some(c.annee_id) == annee).map(|c| (c.id.to_string(), c.libelle.clone())));
                    let mut or = vec![(String::new(), "Choisir un référentiel publié…".to_string())];
                    or.extend(referentiels.iter().filter(|r| r.etat == "publie").map(|r| (r.id.to_string(), format!("{} v{}", r.specialite_code, r.version))));
                    let mut ob = vec![(String::new(), "Choisir une classe rattachée…".to_string())];
                    ob.extend(rattachees.iter().map(|c| (c.id.to_string(), format!("{} (année {})", c.classe_libelle, c.annee_formation))));
                    view! {
                        <form class="fgc-formulaire" on:submit=rattacher novalidate=true>
                            <Selection id="bts-rat-classe" libelle="Classe" valeur=classe options=oc/>
                            <Selection id="bts-rat-ref" libelle="Référentiel" valeur=referentiel options=or/>
                            <Selection id="bts-rat-niv" libelle="Année de formation" valeur=niveau options=vec![("1".into(), "1re année".into()), ("2".into(), "2e année".into())]/>
                            <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Rattacher"</Bouton></div>
                        </form>
                        <div class="fgc-formulaire">
                            <Selection id="bts-cand-classe" libelle="Inscrire les étudiants de" valeur=classe_bts options=ob/>
                            <ChampTexte id="bts-cand-ses" libelle="Session d'examen" valeur=session_examen aide="Année, par exemple 2028."/>
                            {move || apercu.get().map(|m| view! { <p role="status">{m}</p> })}
                            <div class="fgc-actions">
                                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| candidats(false))>"Aperçu"</Bouton>
                                " "<Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| candidats(true))>"Inscrire"</Bouton>
                            </div>
                        </div>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Crédits, diplôme, attestations et saisie des bénéfices d'un candidat.
#[component]
pub fn CreditsAttestations(unite: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let referentiels = c.bts_referentiels(unite).await?;
        let candidats = c.bts_candidats_tous().await?;
        Ok::<_, ApiError>((referentiels, candidats))
    });
    let choisi = RwSignal::new(String::new());
    view! {
        <section class="fgc-section" aria-labelledby="bts-cred">
            <h2 id="bts-cred" class="vs-section-titre">"Crédits, attestations et bénéfices"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((referentiels, candidats))) => {
                    let du_bts: Vec<_> = candidats.into_iter().filter(|c| referentiels.iter().any(|r| r.id == c.referentiel_id)).collect();
                    if du_bts.is_empty() {
                        return view! { <EtatVide titre="Aucun candidat" message="Inscrivez d'abord les candidats depuis leur classe."/> }.into_any();
                    }
                    let mut o = vec![(String::new(), "Choisir un étudiant…".to_string())];
                    o.extend(du_bts.iter().map(|c| (c.id.to_string(), format!("{} (session {})", c.eleve_nom, c.session))));
                    let index: Vec<(String, Uuid, Uuid, String)> = du_bts.iter().map(|c| {
                        let code = referentiels.iter().find(|r| r.id == c.referentiel_id).map(|r| r.specialite_code.clone()).unwrap_or_default();
                        (c.id.to_string(), c.eleve_id, c.referentiel_id, code)
                    }).collect();
                    view! {
                        <Selection id="bts-cred-choix" libelle="Étudiant" valeur=choisi options=o/>
                        {move || {
                            let c = choisi.get();
                            index.iter().find(|(id, ..)| *id == c).map(|(_, e, r, code)| {
                                let (e, r, code) = (*e, *r, code.clone());
                                view! { <Dossier eleve=e referentiel=r specialite=code/> }
                            })
                        }}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Dossier(eleve: Uuid, referentiel: Uuid, specialite: String) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let credits = c.bts_credits(eleve, referentiel).await?;
        let attestations = c.bts_attestations(eleve).await?;
        Ok::<_, ApiError>((credits, attestations))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let conseil = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let preuve = RwSignal::new(None::<FichierChoisi>);
    let releve = RwSignal::new(None::<FichierChoisi>);
    let epreuve = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let session_obt = RwSignal::new(String::new());
    let forme = RwSignal::new("globale".to_string());
    let specialite = StoredValue::new(specialite);
    let delivrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(j) = conseil.get_untracked().trim().parse::<NaiveDate>() else {
            ecr.erreur
                .set(Some("Date du conseil de classe : AAAA-MM-JJ.".to_string()));
            return;
        };
        ecr.lancer(async move {
            session::client()
                .bts_delivrer_attestation(eleve, referentiel, j)
                .await?;
            Ok("Attestation délivrée ; l'étudiant est prévenu.".to_string())
        });
    };
    let diplome = move |_| {
        let (r, f) = (reference.get_untracked(), preuve.get_untracked());
        ecr.lancer(async move {
            let piece = match &f {
                Some(f) => Some(deposer(f).await?),
                None => None,
            };
            session::client()
                .bts_diplome(eleve, referentiel, piece, r.trim())
                .await?;
            Ok("Les 120 crédits du diplôme sont attribués.".to_string())
        });
    };
    let saisir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(n), Ok(s), Some(f)) = (
            note_centiemes(&note.get_untracked()),
            session_obt.get_untracked().trim().parse::<i16>(),
            releve.get_untracked(),
        ) else {
            ecr.erreur.set(Some(
                "Indiquez la note, la session et le relevé officiel.".to_string(),
            ));
            return;
        };
        let (e, fo, sp) = (
            epreuve.get_untracked(),
            forme.get_untracked(),
            specialite.get_value(),
        );
        ecr.lancer(async move {
            let piece = deposer(&f).await?;
            session::client()
                .bts_saisir_benefice(eleve, &sp, &e, n, s, &fo, piece)
                .await?;
            Ok("Bénéfice enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((credits, attestations))) => {
                let total: i32 = credits.iter().filter(|c| c.acquis == Some(true)).map(|c| i32::from(c.credits)).sum();
                let mut oe = vec![(String::new(), "Choisir une épreuve…".to_string())];
                oe.extend(credits.iter().map(|c| (c.epreuve_code.clone(), format!("{} {}", c.epreuve_code, c.libelle))));
                view! {
                    <p>{format!("Crédits acquis : {total} / 120.")}</p>
                    <ul>{credits.into_iter().filter(|c| !c.facultative).map(|c| view! { <LigneCredit c=c eleve=eleve referentiel=referentiel ecr=ecr/> }).collect_view()}</ul>
                    <RelevesNotes eleve=eleve/>
                    <h3>"Attestation descriptive"</h3>
                    {(!attestations.is_empty()).then(|| view! {
                        <ul>{attestations.into_iter().map(|a| {
                            let aid = a.id;
                            view! {
                                <li>
                                    {format!("{} · {} crédits · délivrée le {}{}", a.specialite_code, a.total_credits, crate::noyau::temps::date_longue(crate::noyau::temps::a_paris(a.delivree_le).date()), if a.remplacee { " · remplacée" } else { "" })}
                                    " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                        ecr.lancer(async move {
                                            let o = session::client().bts_attestation_pdf(aid).await?;
                                            enregistrer_telechargement("attestation-bts.pdf", "application/pdf", &o).map_err(ApiError::Invalide)?;
                                            Ok("Attestation téléchargée.".to_string())
                                        });
                                    })>"Télécharger"</Bouton>
                                </li>
                            }
                        }).collect_view()}</ul>
                    })}
                    <form class="fgc-formulaire" on:submit=delivrer novalidate=true>
                        <ChampTexte id="bts-att-conseil" libelle="Conseil de classe consulté le" valeur=conseil aide="AAAA-MM-JJ" requis=true/>
                        <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Délivrer l'attestation"</Bouton></div>
                    </form>
                    <details>
                        <summary>"Diplôme obtenu : attribuer les 120 crédits"</summary>
                        <div class="fgc-formulaire">
                            <ChampPiece id="bts-dip-piece" libelle="Relevé ou décision du jury" fichier=preuve/>
                            <ChampTexte id="bts-dip-ref" libelle="Ou référence de la décision" valeur=reference/>
                            <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(diplome)>"Attribuer les 120 crédits"</Bouton></div>
                        </div>
                    </details>
                    <details>
                        <summary>"Saisir un bénéfice de note (relevé officiel)"</summary>
                        <form class="fgc-formulaire" on:submit=saisir novalidate=true>
                            <Selection id="bts-ben-ep" libelle="Épreuve" valeur=epreuve options=oe.clone()/>
                            <ChampTexte id="bts-ben-note" libelle="Note sur 20" valeur=note requis=true/>
                            <ChampTexte id="bts-ben-ses" libelle="Session d'obtention" valeur=session_obt requis=true/>
                            <Selection id="bts-ben-forme" libelle="Forme d'origine" valeur=forme options=vec![("globale".into(), "Globale".into()), ("progressive".into(), "Progressive".into())]/>
                            <ChampPiece id="bts-ben-releve" libelle="Relevé officiel" fichier=releve/>
                            <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton></div>
                        </form>
                    </details>
                }.into_any()
            }
        }}
    }
}

#[component]
fn LigneCredit(c: CreditBts, eleve: Uuid, referentiel: Uuid, ecr: Ecriture) -> impl IntoView {
    let ep = c.epreuve_id;
    let motif = RwSignal::new(String::new());
    let retirer = RwSignal::new(false);
    let etat = match c.acquis {
        Some(true) => "acquis",
        Some(false) => "retiré",
        None => "non décidé",
    };
    let fondement = c
        .propose_fondement
        .clone()
        .unwrap_or_else(|| "unite_validee".to_string());
    let propose = c.propose_fondement.is_some();
    view! {
        <li>
            {format!("{} {} : {} crédits, coefficient {} — {etat}", c.unite_code, c.libelle, c.credits, centiemes(i64::from(c.coefficient_centiemes)))}
            {propose.then_some(" · bénéfice : acquisition proposée")}
            {(c.acquis != Some(true)).then(|| {
                let f = fondement.clone();
                view! {
                    " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                        let f = f.clone();
                        ecr.lancer(async move {
                            session::client().bts_decider_credit(eleve, referentiel, ep, true, &f, None).await?;
                            Ok("Crédits décidés.".to_string())
                        });
                    })>"Valider l'unité"</Bouton>
                }
            })}
            {(c.acquis == Some(true)).then(|| view! {
                " "<Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| retirer.set(true))>"Retirer"</Bouton>
                {move || retirer.get().then(|| view! {
                    <ChampTexte id="bts-cred-motif" libelle="Motif du retrait" valeur=motif requis=true/>
                    <Bouton en_cours=ecr.en_cours desactive=Signal::derive(move || motif.get().trim().is_empty()) on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        ecr.lancer(async move {
                            session::client().bts_decider_credit(eleve, referentiel, ep, false, "retrait", Some(m.trim())).await?;
                            Ok("Crédits retirés.".to_string())
                        });
                    })>"Confirmer le retrait"</Bouton>
                })}
            })}
        </li>
    }
}

/// Contrôle des stages d'une classe rattachée (lecture).
#[component]
pub fn StagesBts(unite: Uuid) -> impl IntoView {
    let classes =
        LocalResource::new(move || async move { session::client().bts_classes(unite).await });
    let choisi = RwSignal::new(String::new());
    view! {
        <section class="fgc-section" aria-labelledby="bts-st">
            <h2 id="bts-st" class="vs-section-titre">"Stages"</h2>
            <p>"Les périodes se saisissent dans les stages ; l'écran compare leur durée au référentiel."</p>
            {move || match classes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisir une classe…".to_string())];
                    o.extend(l.iter().map(|c| (c.id.to_string(), c.classe_libelle.clone())));
                    view! {
                        <Selection id="bts-st-cl" libelle="Classe" valeur=choisi options=o/>
                        {move || choisi.get().parse::<Uuid>().ok().map(|c| view! { <ControleStages classe=c/> })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn ControleStages(classe: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bts_stages(classe).await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun candidat dans cette classe" message="Inscrivez les candidats pour contrôler leurs stages."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().map(|s| {
                    let mut t = format!("{} : {} semaine(s)", s.eleve_nom, semaines(s.semaines_dixiemes));
                    if s.sans_objet {
                        t = format!("{} : sans objet (la période en entreprise en tient lieu)", s.eleve_nom);
                    } else if let Some(m) = s.minimum_semaines {
                        t.push_str(&format!(" sur {m} attendue(s)"));
                    }
                    if s.sous_minimum { t.push_str(" · sous le minimum"); }
                    if s.gratification { t.push_str(" · gratification obligatoire (plus de 2 mois)"); }
                    if s.plafond { t.push_str(" · plafond de 6 mois dépassé"); }
                    view! { <li>{t}</li> }
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

/// Heures en STS pondérées à 1,25 (affichage, aucun envoi vers la paie).
#[component]
pub fn PonderationSts(annee: Option<Uuid>) -> impl IntoView {
    let vue = LocalResource::new(move || async move {
        match annee {
            Some(a) => session::client().bts_ponderation(a).await.map(Some),
            None => Ok(None),
        }
    });
    view! {
        <section class="fgc-section" aria-labelledby="bts-pond">
            <h2 id="bts-pond" class="vs-section-titre">"Pondération des heures en section de technicien supérieur"</h2>
            {move || match vue.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Aucune année courante" message="Définissez l'année scolaire courante."/> }.into_any(),
                Some(Ok(Some(v))) => view! {
                    <p>{format!("Coefficient {} ({}). Affichage seulement : rien n'est transmis à la paie.", centiemes(v.coefficient_centiemes), v.source)}</p>
                    <ul>{v.lignes.into_iter().map(|l| view! {
                        <li>{format!("{} : {} h, soit {} h pondérées", l.agent_nom, centiemes(l.heures_centiemes), centiemes(l.ponderees_centiemes))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Raccourci de l'accueil vers « Mon BTS », seulement pour un étudiant qui a un dossier d'examen.
#[component]
pub fn LienMonBts() -> impl IntoView {
    let droits = crate::noyau::coquille::use_droits();
    let dossier = LocalResource::new(move || {
        let concerne = droits.get().mes_absences || droits.get().portail_famille;
        async move {
            concerne
                && session::client()
                    .bts_moi()
                    .await
                    .is_ok_and(|l| !l.is_empty())
        }
    });
    view! {
        {move || (dossier.get() == Some(true)).then(|| view! {
            <p><a href=crate::noyau::navigation::MON_BTS>"Mon BTS : mes épreuves, mes crédits et mes attestations"</a></p>
        })}
    }
}

/// Relevés de notes (PDF) par période de notes : moyennes, évaluations publiées et, en CPGE, colles. Le serveur juge le droit.
#[component]
fn RelevesNotes(eleve: Uuid) -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {}));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match periodes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <h3>"Relevés de notes"</h3>
                <ul>{l.into_iter().map(|p| { let periode = p.id; view! {
                    <li>
                        {p.libelle}
                        " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                            ecr.lancer(async move {
                                let o = session::client().releve_notes_postbac_pdf(eleve, periode).await?;
                                enregistrer_telechargement("releve-notes.pdf", "application/pdf", &o).map_err(ApiError::Invalide)?;
                                Ok("Relevé téléchargé.".to_string())
                            });
                        })>"Télécharger le relevé (PDF)"</Bouton>
                    </li>
                }}).collect_view()}</ul>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// « Mon BTS » de l'étudiant, en lecture.
#[component]
pub fn PageMonBts() -> impl IntoView {
    let vue = LocalResource::new(|| async move { session::client().bts_moi().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {}));
    view! {
        <leptos_meta::Title text="Mon BTS"/>
        <h1>"Mon BTS"</h1>
        <RetourEcriture ecriture=ecr/>
        {move || match vue.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de votre BTS…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Pas de dossier BTS" message="Votre inscription à l'examen n'est pas encore enregistrée."/> }.into_any(),
            Some(Ok(l)) => {
                // Un relevé par étudiant, même avec plusieurs candidatures.
                let mut eleves: Vec<(Uuid, String)> = l.iter().map(|m| (m.eleve_id, m.eleve_nom.clone())).collect();
                eleves.sort();
                eleves.dedup();
                view! {
                {l.into_iter().map(|m| view! {
                    <section class="fgc-section">
                        <h2 class="vs-section-titre">{format!("{} — {}, session {}", m.eleve_nom, m.specialite, m.session)}</h2>
                        <p>{format!("{}, forme {}.", libelle_voie(&m.voie), m.forme)}</p>
                        <h3>"Mes épreuves"</h3>
                        <ul>{m.modes.into_iter().map(|e| view! { <li>{format!("{} {} : {}", e.epreuve_code, e.libelle, e.mode.as_deref().map(libelle_mode).unwrap_or("mode à fixer"))}</li> }).collect_view()}</ul>
                        <h3>"Prochaines situations de CCF"</h3>
                        {if m.ccf_a_venir.is_empty() { view! { <p>"Aucune date prévue."</p> }.into_any() } else {
                            view! { <ul>{m.ccf_a_venir.into_iter().map(|c| view! { <li>{format!("{} : {}", crate::noyau::temps::date_heure_paris(c.prevue_le), c.libelle)}</li> }).collect_view()}</ul> }.into_any()
                        }}
                        <h3>{format!("Crédits : {} / 120", m.total_credits)}</h3>
                        <ul>{m.credits.into_iter().map(|c| view! { <li>{format!("{} {} : {}", c.unite_code, c.libelle, if c.acquis { format!("{} crédits", c.credits) } else { "retiré".to_string() })}</li> }).collect_view()}</ul>
                        {(!m.attestations.is_empty()).then(|| view! {
                            <h3>"Attestations"</h3>
                            <ul>{m.attestations.into_iter().map(|a| { let aid = a.id; view! {
                                <li>{format!("Délivrée le {} : {} crédits{}", crate::noyau::temps::date_longue(crate::noyau::temps::a_paris(a.delivree_le).date()), a.total_credits, if a.remplacee { " (remplacée)" } else { "" })}
                                    " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                        ecr.lancer(async move {
                                            let o = session::client().bts_attestation_pdf(aid).await?;
                                            enregistrer_telechargement("attestation-bts.pdf", "application/pdf", &o).map_err(ApiError::Invalide)?;
                                            Ok("Attestation téléchargée.".to_string())
                                        });
                                    })>"Télécharger"</Bouton>
                                </li>
                            }}).collect_view()}</ul>
                        })}
                        {(!m.benefices.is_empty()).then(|| view! {
                            <h3>"Notes conservées"</h3>
                            <ul>{m.benefices.into_iter().map(|b| view! { <li>{format!("{} : {} (jusqu'à la session {}){}", b.epreuve_code, centiemes(i64::from(b.note_centiemes)), b.valable_jusqu_session, if b.renonce_le.is_some() { " · renoncée" } else { "" })}</li> }).collect_view()}</ul>
                        })}
                        {(!m.stages.is_empty()).then(|| view! {
                            <h3>"Stages prévus"</h3>
                            <ul>{m.stages.into_iter().map(|s| view! { <li>{format!("{} : du {} au {}", s.libelle, s.du.format("%d/%m/%Y"), s.au.format("%d/%m/%Y"))}</li> }).collect_view()}</ul>
                        })}
                    </section>
                }).collect_view()}
                {eleves.into_iter().map(|(eleve, nom)| view! {
                    <section class="fgc-section">
                        <h2 class="vs-section-titre">{nom}</h2>
                        <RelevesNotes eleve=eleve/>
                    </section>
                }).collect_view()}
            }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_notes_et_durees_s_ecrivent_a_la_francaise() {
        assert_eq!(centiemes(1250), "12,50");
        assert_eq!(note_centiemes("12,5"), Some(1250));
        assert_eq!(note_centiemes("21"), None);
        assert_eq!(semaines(45), "4,5");
    }
}
