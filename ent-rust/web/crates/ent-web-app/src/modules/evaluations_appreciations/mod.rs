//! **Appréciations** (socle 21, lot V6 ; `21_EVALUATIONS.md` §12 et §17.10, EVA-194 à EVA-206, R-V35).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Saisie en série d'un cours : brouillon, validation, historique, banque de phrases | `/web/evaluations/appreciations` | professeur du cours (lecture : `notes.lire`) |
//! | Relecture des appréciations d'un élève et remarque à l'auteur | `/web/evaluations/relecture-appreciations` | professeur principal, `bulletins.publier`, `notes.corriger` |
//! | Remarques reçues et faites | `/web/evaluations/remarques-appreciations` | personnel |
//! | Ma banque de phrases et mots à éviter | `/web/evaluations/banque-phrases` | personnel ; mots : `bulletins.publier` ou `notes.corriger` |
//!
//! Règles d'écran : le serveur décide de tout (fenêtre de saisie, limite par type, version, contrôles de cohérence,
//! droits) ; les contrôles sont **des avertissements non bloquants**, affichés tels que le serveur les donne ; un
//! brouillon d'un autre enseignant est signalé sans jamais montrer son texte ; une remarque ne va jamais à la
//! famille ; une ligne ne part que si elle a changé ; un conflit de version est dit, jamais écrasé ; aucun
//! identifiant n'est affiché.

pub mod modele;

use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v6::{AppreciationV6Dto, LigneSerieDto, PhraseBanqueDto};
use ent_web_api::{ApiError, EleveClasseApi, EnseignementApi};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};
use modele::{
    compteur, corps_phrase, corps_saisie, depasse, inserer_phrase, libelle_appreciation,
    libelle_etat, libelle_type, messages_controles, moyenne_texte, phrase_ligne, texte_initial,
    texte_mot, texte_remarque, CibleSaisie,
};

const RACINE: &str = "/web/evaluations";

fn periode_par_defaut(periodes: &[PeriodeNotesDto]) -> String {
    let jour = aujourdhui();
    periodes
        .iter()
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .or_else(|| periodes.last())
        .map(|p| p.id.to_string())
        .unwrap_or_default()
}

fn options_periodes(periodes: &[PeriodeNotesDto]) -> Vec<(String, String)> {
    periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect()
}

#[component]
fn LiensAppreciations() -> impl IntoView {
    view! {
        <nav class="eva6-liens" aria-label="Appréciations">
            <LienBouton href=format!("{RACINE}/appreciations") variante=Variante::Secondaire>"Saisie en série"</LienBouton>
            <LienBouton href=format!("{RACINE}/relecture-appreciations") variante=Variante::Secondaire>"Relecture"</LienBouton>
            <LienBouton href=format!("{RACINE}/remarques-appreciations") variante=Variante::Secondaire>"Remarques"</LienBouton>
            <LienBouton href=format!("{RACINE}/banque-phrases") variante=Variante::Secondaire>"Banque de phrases"</LienBouton>
        </nav>
    }
}

// ═══════════════════════════════════ Saisie en série ═══════════════════════════════════

#[component]
pub fn PageAppreciations() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let enseignements = client.mes_enseignements(aujourdhui()).await?;
        let periodes = client.periodes_notes_annee().await?;
        Ok::<_, ApiError>((enseignements, periodes))
    });
    view! {
        <Title text="Appréciations"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Appréciations".to_string()
            sous_titre="Écrire les appréciations d'un cours, élève par élève, avec la moyenne à côté.".to_string()
        />
        <LiensAppreciations/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enseignements…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((e, _))) if e.iter().all(|x| x.cours_id.is_none()) => view! {
                <EtatVide titre="Aucun enseignement" message="Aucun cours ne vous est rattaché : rien à apprécier ici."/>
            }.into_any(),
            Some(Ok((_, p))) if p.is_empty() => view! {
                <EtatVide titre="Aucune période" message="Les périodes de notes ne sont pas encore définies."/>
            }.into_any(),
            Some(Ok((e, p))) => view! { <ChoixCours enseignements=e periodes=p/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixCours(
    enseignements: Vec<EnseignementApi>,
    periodes: Vec<PeriodeNotesDto>,
) -> impl IntoView {
    let cours = RwSignal::new(String::new());
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir un cours…".to_string()))
            .chain(
                enseignements
                    .iter()
                    .filter_map(|e| e.cours_id.map(|c| (c.to_string(), e.libelle.clone()))),
            )
            .collect();
    let options_p = options_periodes(&periodes);
    view! {
        <div class="eva6-ligne">
            <Selection id="eva6-cours".to_string() libelle="Cours".to_string() valeur=cours options=options/>
            <Selection id="eva6-periode".to_string() libelle="Période".to_string() valeur=periode options=options_p/>
        </div>
        {move || match (Uuid::parse_str(&cours.get()).ok(), Uuid::parse_str(&periode.get()).ok()) {
            (Some(c), Some(p)) => view! { <ZoneSerie cours=c periode=p/> }.into_any(),
            _ => view! { <EtatVide titre="Choisissez un cours" message="La saisie en série se fait pour un cours et une période."/> }.into_any(),
        }}
    }
}

#[component]
fn ZoneSerie(cours: Uuid, periode: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let serie = LocalResource::new(move || {
        version.track();
        async move { session::client().eva6_serie(cours, periode).await }
    });
    let banque = LocalResource::new(move || async {
        session::client().eva6_banque().await.unwrap_or_default()
    });
    view! {
        {move || match serie.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de la série…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| serie.refetch())/>
            }.into_any(),
            Some(Ok(s)) => {
                let limite = s.limite;
                let peut = s.peut_saisir;
                let titre = s.libelle.clone();
                let lignes = s.eleves.clone();
                view! {
                    <section class="classe-section" aria-labelledby="eva6-serie">
                        <h2 id="eva6-serie">{titre}</h2>
                        {(!peut).then(|| view! {
                            <Alerte
                                niveau=Niveau::Info
                                titre="Vous ne pouvez pas écrire d'appréciation sur ce cours pour le moment : lecture seule.".to_string()
                            />
                        })}
                        <p class="texte-attenue">
                            {format!("Limite : {limite} caractères. Un brouillon n'est lu que par vous ; les avertissements ne bloquent rien.")}
                        </p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| version.update(|v| *v += 1))>
                            "Recharger la série (efface les saisies non enregistrées)"
                        </Bouton>
                        <ul class="eva6-serie">
                            {lignes.into_iter().map(|l| view! {
                                <LigneAppreciation
                                    ligne=l
                                    cours=cours
                                    periode=periode
                                    limite=limite
                                    peut=peut
                                    banque=banque
                                />
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
fn LigneAppreciation(
    ligne: LigneSerieDto,
    cours: Uuid,
    periode: Uuid,
    limite: usize,
    peut: bool,
    banque: LocalResource<Vec<PhraseBanqueDto>>,
) -> impl IntoView {
    let eleve = ligne.eleve_id;
    let nom = format!("{} {}", ligne.prenom, ligne.nom);
    let phrase = phrase_ligne(&ligne);
    let moyenne = moyenne_texte(ligne.moyenne_m);
    let nb = ligne.nb_comptees;
    let ouverte = ligne.saisie_ouverte && peut;
    let autre = ligne.brouillon_d_un_autre;
    let texte = RwSignal::new(texte_initial(&ligne));
    let courante = RwSignal::new(ligne.appreciation.clone());
    let controles = RwSignal::new(ligne.controles.clone());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let choix_phrase = RwSignal::new(String::new());
    let historique = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let identifiant_champ = format!("eva6-texte-{eleve}");
    let enregistrer = move |valider: bool| {
        let cible = CibleSaisie {
            periode_id: periode,
            eleve_id: eleve,
            type_appreciation: "cours".to_string(),
            cours_id: Some(cours),
            version_attendue: courante.get_untracked().map(|a| a.version),
            limite,
        };
        match corps_saisie(
            &cible,
            &texte.get_untracked(),
            valider,
            &motif.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client().eva6_saisir(&corps).await?;
                    texte.set(r.appreciation.texte.clone());
                    controles.set(r.controles);
                    let message = if r.appreciation.etat == "validee" {
                        "Appréciation validée."
                    } else {
                        "Brouillon enregistré."
                    };
                    courante.set(Some(r.appreciation));
                    Ok(message.to_string())
                });
            }
        }
    };
    let jeter = move |_| {
        let Some(a) = courante.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().eva6_jeter(a.id, a.version).await?;
            courante.set(None);
            texte.set(String::new());
            controles.set(Vec::new());
            Ok("Brouillon jeté.".to_string())
        });
    };
    let options_banque = move || {
        std::iter::once((
            String::new(),
            "Insérer une phrase de ma banque…".to_string(),
        ))
        .chain(
            banque
                .get()
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.id.to_string(), p.texte)),
        )
        .collect::<Vec<_>>()
    };
    let inserer = move |_| {
        let id = choix_phrase.get_untracked();
        if let Some(p) = banque
            .get_untracked()
            .unwrap_or_default()
            .into_iter()
            .find(|p| p.id.to_string() == id)
        {
            texte.update(|t| *t = inserer_phrase(t, &p.texte));
        }
        choix_phrase.set(String::new());
    };
    let jetable = move || {
        courante
            .get()
            .is_some_and(|a| a.etat == "brouillon" && a.de_moi)
    };
    let id_historique = move || courante.get().map(|a| a.id);
    view! {
        <li class="eva6-ligne-eleve">
            <h3>{nom}</h3>
            <p class="texte-attenue">
                <span class="ui-sr">{phrase}". "</span>
                {format!("Moyenne du cours : {moyenne} ({nb} note(s) comptée(s))")}
                " "
                {move || courante.get().map(|a| view! {
                    <Badge
                        libelle=libelle_etat(&a.etat).to_string()
                        ton=if a.etat == "validee" { TonEtat::Ok } else { TonEtat::Info }
                    />
                })}
            </p>
            {autre.then(|| view! {
                <p class="texte-attenue">"Un autre enseignant a un brouillon sur cette appréciation ; son texte n'est pas affiché."</p>
            })}
            <ZoneTexte
                id=identifiant_champ
                libelle="Appréciation".to_string()
                valeur=texte
                desactive=Signal::derive(move || !ouverte)
                erreur=Signal::derive(move || erreur.get())
            />
            <p class=move || if depasse(&texte.get(), limite) { "eva6-compteur eva6-compteur--depasse" } else { "eva6-compteur" }>
                {move || compteur(&texte.get(), limite)}
            </p>
            {move || {
                let m = messages_controles(&controles.get());
                (!m.is_empty()).then(|| view! {
                    <Alerte niveau=Niveau::Avertissement titre="À vérifier (non bloquant)".to_string()>
                        <ul>{m.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                    </Alerte>
                })
            }}
            {ouverte.then(|| view! {
                <div class="eva6-actions">
                    {move || view! { <Selection id=format!("eva6-banque-{eleve}") libelle="Banque de phrases".to_string() valeur=choix_phrase options=options_banque()/> }}
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(inserer)>"Insérer la phrase"</Bouton>
                </div>
                <ChampTexte
                    id=format!("eva6-motif-{eleve}")
                    libelle="Motif de correction (fenêtre fermée, direction seulement, 10 caractères au moins)".to_string()
                    valeur=motif
                />
                <div class="eva6-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(false))>
                        "Enregistrer le brouillon"
                    </Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(true))>
                        "Valider"
                    </Bouton>
                    {move || jetable().then(|| view! {
                        <Bouton variante=Variante::Danger on_click=Callback::new(jeter)>"Jeter le brouillon"</Bouton>
                    })}
                </div>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || id_historique().map(|id| view! {
                <Case id=format!("eva6-histo-{eleve}") libelle="Voir l'historique des versions".to_string() coche=historique/>
                {move || historique.get().then(|| view! { <Historique id=id version=courante/> })}
            })}
        </li>
    }
}

#[component]
fn Historique(id: Uuid, version: RwSignal<Option<AppreciationV6Dto>>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get().map(|a| a.version);
        async move { session::client().eva6_historique(id).await }
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de l'historique…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune version antérieure."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ol class="eva6-historique">
                    {l.into_iter().map(|v| {
                        let motif = v.motif_correction.map(|m| format!(" — correction, motif : {m}")).unwrap_or_default();
                        let ia = if v.aide_ia { " — rédigée avec aide" } else { "" };
                        view! {
                            <li>
                                <strong>{format!("Version {} ({}), {}", v.version, libelle_etat(&v.etat).to_lowercase(), date_heure_paris(v.le))}</strong>
                                {format!("{}{motif}{ia}", if v.de_moi { " — de vous" } else { "" })}
                                <br/>{v.texte}
                            </li>
                        }
                    }).collect_view()}
                </ol>
            }.into_any(),
        }}
    }
}

// ═══════════════════════════════════ Relecture d'un élève ═══════════════════════════════════

#[component]
pub fn PageRelecture() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let classes = client.classes(aujourdhui()).await?;
        let periodes = client.periodes_notes_annee().await?;
        Ok::<_, ApiError>((classes, periodes))
    });
    view! {
        <Title text="Relecture des appréciations"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Relecture des appréciations".to_string()
            sous_titre="Relire toutes les appréciations d'un élève avant le conseil et écrire une remarque à leur auteur.".to_string()
        />
        <LiensAppreciations/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((c, _))) if c.is_empty() => view! {
                <EtatVide titre="Aucune classe" message="Aucune classe n'est visible pour vous."/>
            }.into_any(),
            Some(Ok((c, p))) => view! { <ChoixEleve classes=c periodes=p/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixEleve(
    classes: Vec<ent_web_api::ClasseApi>,
    periodes: Vec<PeriodeNotesDto>,
) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let eleve = RwSignal::new(String::new());
    let options_classes: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une classe…".to_string()))
            .chain(
                classes
                    .iter()
                    .map(|c| (c.id.to_string(), c.libelle.clone())),
            )
            .collect();
    let options_p = options_periodes(&periodes);
    let eleves = LocalResource::new(move || {
        let c = Uuid::parse_str(&classe.get()).ok();
        async move {
            match c {
                None => Ok(Vec::<EleveClasseApi>::new()),
                Some(c) => session::client()
                    .classe(c, aujourdhui())
                    .await
                    .map(|d| d.eleves),
            }
        }
    });
    view! {
        <div class="eva6-ligne">
            <Selection id="eva6r-classe".to_string() libelle="Classe".to_string() valeur=classe options=options_classes/>
            <Selection id="eva6r-periode".to_string() libelle="Période".to_string() valeur=periode options=options_p/>
            {move || match eleves.get() {
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un élève…".to_string()))
                        .chain(l.into_iter().map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom))))
                        .collect();
                    view! { <Selection id="eva6r-eleve".to_string() libelle="Élève".to_string() valeur=eleve options=options/> }.into_any()
                }
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/>
                }.into_any(),
                None => ().into_any(),
            }}
        </div>
        {move || match (Uuid::parse_str(&eleve.get()).ok(), Uuid::parse_str(&periode.get()).ok()) {
            (Some(e), Some(p)) => view! { <ZoneRelecture eleve=e periode=p/> }.into_any(),
            _ => view! { <EtatVide titre="Choisissez un élève" message="La relecture se fait pour un élève et une période."/> }.into_any(),
        }}
    }
}

#[component]
fn ZoneRelecture(eleve: Uuid, periode: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .eva6_appreciations_eleve(eleve, periode)
            .await
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des appréciations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(d)) if d.appreciations.is_empty() => view! {
                <EtatVide titre="Aucune appréciation" message="Aucune appréciation validée pour cet élève et cette période."/>
            }.into_any(),
            Some(Ok(d)) => view! {
                <section class="classe-section" aria-labelledby="eva6r-liste">
                    <h2 id="eva6r-liste">"Appréciations de l'élève"</h2>
                    <p class="texte-attenue">
                        "Dans l'ordre du bulletin. Une remarque est adressée à l'auteur de la version relue et n'est jamais montrée à la famille."
                    </p>
                    <ul class="eva6-serie">
                        {d.appreciations.into_iter().map(|a| view! { <AppreciationRelue a=a/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn AppreciationRelue(a: AppreciationV6Dto) -> impl IntoView {
    let titre = libelle_appreciation(&a);
    let id = a.id;
    let version = a.version;
    let ouvert = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        ouvert.set(false);
        texte.set(String::new());
    }));
    let envoyer = move |_| match texte_remarque(&texte.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(t) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().eva6_remarquer(id, &t, version).await?;
                Ok("Remarque envoyée à l'auteur.".to_string())
            });
        }
    };
    view! {
        <li class="eva6-ligne-eleve">
            <h3>{titre}</h3>
            <p>{a.texte.clone()}</p>
            <p class="texte-attenue">{format!("Version {} du {}", a.version, date_heure_paris(a.maj_le))}</p>
            {(!a.de_moi).then(|| view! {
                <Case id=format!("eva6r-remarque-{id}") libelle="Écrire une remarque à l'auteur".to_string() coche=ouvert/>
            })}
            {move || ouvert.get().then(|| view! {
                <ZoneTexte
                    id=format!("eva6r-texte-{id}")
                    libelle="Remarque (3 à 500 caractères)".to_string()
                    valeur=texte
                    requis=true
                    erreur=Signal::derive(move || erreur.get())
                />
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
                    "Envoyer la remarque"
                </Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
        </li>
    }
}

// ═══════════════════════════════════ Remarques reçues et faites ═══════════════════════════════════

#[component]
pub fn PageRemarques() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async { session::client().eva6_remarques().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Remarques sur les appréciations"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Remarques sur les appréciations".to_string()
            sous_titre="Ce que le professeur principal ou la direction vous a signalé, et ce que vous avez signalé.".to_string()
        />
        <LiensAppreciations/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des remarques…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune remarque" message="Aucune remarque reçue ni envoyée."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-tableau eva6-tableau">
                    <caption class="ui-sr">"Remarques sur les appréciations"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Date"</th>
                            <th scope="col">"Sens"</th>
                            <th scope="col">"Appréciation visée"</th>
                            <th scope="col">"Remarque"</th>
                            <th scope="col">"État"</th>
                            <th scope="col"><span class="ui-sr">"Actions"</span></th>
                        </tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            let peut = !r.de_moi && !r.traitee;
                            view! {
                                <tr>
                                    <th scope="row">{date_heure_paris(r.cree_le)}</th>
                                    <td>{if r.de_moi { "Envoyée par vous" } else { "Reçue" }}</td>
                                    <td>{format!("{} (version {})", libelle_type(&r.type_appreciation), r.version)}</td>
                                    <td class="eva6-cellule-texte">{r.texte}</td>
                                    <td>
                                        <Badge
                                            libelle=if r.traitee { "Traitée" } else { "À traiter" }.to_string()
                                            ton=if r.traitee { TonEtat::Ok } else { TonEtat::Avertissement }
                                        />
                                    </td>
                                    <td>
                                        {peut.then(|| view! {
                                            <Bouton
                                                variante=Variante::Secondaire
                                                en_cours=ecriture.en_cours
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().eva6_traiter_remarque(id).await?;
                                                        Ok("Remarque marquée comme traitée.".to_string())
                                                    });
                                                })
                                            >
                                                "Marquer comme traitée"
                                            </Bouton>
                                        })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}

// ═══════════════════════════════════ Banque de phrases et mots à éviter ═══════════════════════════════════

#[component]
pub fn PageBanque() -> impl IntoView {
    view! {
        <Title text="Banque de phrases"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Banque de phrases".to_string()
            sous_titre="Vos phrases toutes prêtes, à insérer dans une appréciation, et les mots que l'établissement demande d'éviter.".to_string()
        />
        <LiensAppreciations/>
        <MaBanque/>
        <MotsAEviter/>
    }
}

#[component]
fn MaBanque() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async { session::client().eva6_banque().await }
    });
    let texte = RwSignal::new(String::new());
    let etiquettes = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        texte.set(String::new());
        etiquettes.set(String::new());
    }));
    let ajouter = move |_| match corps_phrase(&texte.get_untracked(), &etiquettes.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(corps) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().eva6_ajouter_phrase(&corps).await?;
                Ok("Phrase ajoutée à votre banque.".to_string())
            });
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="eva6b-banque">
            <h2 id="eva6b-banque">"Ma banque de phrases"</h2>
            <p class="texte-attenue">
                "Personnelle : personne d'autre ne la voit. Une phrase déjà présente n'est pas ajoutée deux fois."
            </p>
            <ZoneTexte
                id="eva6b-texte".to_string()
                libelle="Nouvelle phrase (500 caractères au plus)".to_string()
                valeur=texte
                requis=true
                erreur=Signal::derive(move || erreur.get())
            />
            <ChampTexte id="eva6b-etiquettes".to_string() libelle="Étiquettes (facultatif)".to_string() valeur=etiquettes/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>
                "Ajouter la phrase"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de votre banque…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Votre banque est vide."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="eva6-serie">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            view! {
                                <li class="eva6-ligne-eleve">
                                    <p>{p.texte}</p>
                                    {p.etiquettes.map(|e| view! { <p class="texte-attenue">{format!("Étiquettes : {e}")}</p> })}
                                    <Bouton
                                        variante=Variante::Secondaire
                                        en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().eva6_retirer_phrase(id).await?;
                                                Ok("Phrase retirée.".to_string())
                                            });
                                        })
                                    >
                                        "Retirer la phrase"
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

#[component]
fn MotsAEviter() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async { session::client().eva6_mots_interdits().await }
    });
    let moteur = use_droits_moteur();
    let mot = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        mot.set(String::new());
    }));
    let ajouter = move |_| match texte_mot(&mot.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(m) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().eva6_ajouter_mot(&m).await?;
                Ok("Mot ajouté à la liste.".to_string())
            });
        }
    };
    let gere = move || moteur.get().a("bulletins.publier") || moteur.get().a("notes.corriger");
    view! {
        <section class="classe-section" aria-labelledby="eva6b-mots">
            <h2 id="eva6b-mots">"Mots à éviter dans l'établissement"</h2>
            <p class="texte-attenue">
                "Un mot de cette liste déclenche un avertissement, jamais un blocage. La casse est ignorée."
            </p>
            {move || gere().then(|| view! {
                <ChampTexte
                    id="eva6b-mot".to_string()
                    libelle="Nouveau mot ou expression (2 à 60 caractères)".to_string()
                    valeur=mot
                    erreur=Signal::derive(move || erreur.get())
                />
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>
                    "Ajouter à la liste"
                </Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la liste…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun mot à éviter n'est défini."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="eva6-serie">
                        {l.into_iter().map(|m| {
                            let id = m.id;
                            view! {
                                <li class="eva6-ligne-eleve">
                                    <strong>{m.mot}</strong>
                                    {move || gere().then(|| view! {
                                        <Bouton
                                            variante=Variante::Secondaire
                                            en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().eva6_retirer_mot(id).await?;
                                                    Ok("Mot retiré de la liste.".to_string())
                                                });
                                            })
                                        >
                                            "Retirer de la liste"
                                        </Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
