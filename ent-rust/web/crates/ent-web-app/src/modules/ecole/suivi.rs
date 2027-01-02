//! Cahier journal, livret par période, ONDE et liste communale de l'école (socle 50, E50-2 à E50-6).
//! Données : routes `/ecoles/*` ; droits, visa et règles de cycle : serveur. L'écran affiche ses refus.

use chrono::NaiveDate;
use ent_web_api::{ClasseApi, EleveClasseApi, LivretPeriodeApi, PageCahierJournalApi};
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_suivi::{
    appreciation_valide, debut_annee_scolaire, entrees_a_envoyer, libelle_anomalie_onde,
    libelle_domaine, libelle_nature_onde, maitrise_de, positions_a_envoyer, EntreeEdition,
    DOMAINES, MAITRISES, PERIODES,
};
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn options_classes(classes: &[ClasseApi]) -> Vec<(String, String)> {
    classes
        .iter()
        .map(|c| (c.id.to_string(), c.libelle.clone()))
        .collect()
}

fn options_domaines() -> Vec<(String, String)> {
    DOMAINES
        .iter()
        .map(|d| (d.to_string(), libelle_domaine(d).to_string()))
        .collect()
}

// ───────────────────────────── Cahier journal ─────────────────────────────

#[component]
pub fn PageCahierJournalEcole() -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes_ecole(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let jour = RwSignal::new(aujourdhui().to_string());
    let cible = RwSignal::new(None::<(Uuid, NaiveDate)>);
    let page = LocalResource::new(move || {
        let c = cible.get();
        async move {
            match c {
                None => None,
                Some((cl, j)) => Some(
                    session::client()
                        .cahier_journal_ecole(cl, j)
                        .await
                        .map(|p| (cl, j, p)),
                ),
            }
        }
    });
    let ouvrir = Callback::new(move |_| {
        if let (Ok(c), Ok(j)) = (
            Uuid::parse_str(&classe.get_untracked()),
            NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d"),
        ) {
            cible.set(Some((c, j)));
        }
    });
    view! {
        <Title text="Cahier journal"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Cahier journal".to_string()
            sous_titre="Une page par classe et par jour, entrées par domaine d'apprentissage, visa du directeur.".to_string()
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe" message="Aucune classe ne vous est rattachée."/> }.into_any(),
            Some(Ok(l)) => {
                if classe.get_untracked().is_empty() {
                    classe.set(l[0].id.to_string());
                }
                view! {
                    <div class="ui-barre-filtres">
                        <Selection id="cj-classe" libelle="Classe" valeur=classe options=options_classes(&l)/>
                        <ChampTexte id="cj-jour" libelle="Jour" valeur=jour genre="date"/>
                        <Bouton on_click=ouvrir>"Ouvrir la page"</Bouton>
                    </div>
                }.into_any()
            }
        }}
        <PdfPeriode classe=classe/>
        {move || match page.get() {
            None | Some(None) => ().into_any(),
            Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/> }.into_any(),
            Some(Some(Ok((cl, j, p)))) => view! { <EditionPage classe=cl jour=j page=p recharger=Callback::new(move |_| page.refetch())/> }.into_any(),
        }}
    }
}

/// PDF d'une période, à remettre à l'inspection (lecture seule).
#[component]
fn PdfPeriode(classe: RwSignal<String>) -> impl IntoView {
    let du = RwSignal::new(debut_annee_scolaire(aujourdhui()).to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    view! {
        <div class="ui-barre-filtres">
            <ChampTexte id="cj-pdf-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="cj-pdf-au" libelle="Au" valeur=au genre="date"/>
            {move || Uuid::parse_str(&classe.get()).ok().map(|c| view! {
                <a href=ent_web_api::lien_cahier_journal_pdf(c, &du.get(), &au.get()) target="_blank" rel="external noopener noreferrer">"Période en PDF (inspection, nouvel onglet)"</a>
            })}
        </div>
    }
}

#[derive(Clone, Copy)]
struct EntreeVue {
    /// Identifiant croissant, clé de la liste : un retrait ne doit jamais décaler les cartes affichées.
    id: u32,
    demi: RwSignal<String>,
    domaine: RwSignal<String>,
    contenu: RwSignal<String>,
}

#[component]
fn EditionPage(
    classe: Uuid,
    jour: NaiveDate,
    page: Option<PageCahierJournalApi>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let visee = page.as_ref().is_some_and(|p| p.visee);
    let page_id = page.as_ref().map(|p| p.id);
    // Viser et rouvrir : seuls ceux que le serveur autorise (direction, directeur de l'école).
    let peut_viser = page.as_ref().is_some_and(|p| p.peut_viser);
    let departs: Vec<EntreeVue> = page
        .map(|p| p.entrees)
        .unwrap_or_default()
        .into_iter()
        .zip(0u32..)
        .map(|(e, id)| EntreeVue {
            id,
            demi: RwSignal::new(e.demi_journee),
            domaine: RwSignal::new(e.domaine),
            contenu: RwSignal::new(e.contenu),
        })
        .collect();
    let prochain = StoredValue::new(u32::try_from(departs.len()).unwrap_or(u32::MAX));
    let entrees = RwSignal::new(departs);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let message = RwSignal::new(String::new());

    let ajouter = Callback::new(move |_| {
        let id = prochain.get_value();
        prochain.set_value(id.saturating_add(1));
        entrees.update(|v| {
            v.push(EntreeVue {
                id,
                demi: RwSignal::new("matin".into()),
                domaine: RwSignal::new("francais".into()),
                contenu: RwSignal::new(String::new()),
            })
        })
    });
    let enregistrer = Callback::new(move |_| {
        let lignes: Vec<EntreeEdition> = entrees.with_untracked(|v| {
            v.iter()
                .map(|e| EntreeEdition {
                    demi_journee: e.demi.get_untracked(),
                    domaine: e.domaine.get_untracked(),
                    contenu: e.contenu.get_untracked(),
                })
                .collect()
        });
        let envoi = match entrees_a_envoyer(&lignes) {
            Ok(v) if v.is_empty() => {
                erreur.set(Some("Ajoutez au moins une entrée.".into()));
                return;
            }
            Ok(v) => v,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client()
                .ecrire_cahier_journal_ecole(classe, jour, &envoi)
                .await
            {
                Ok(_) => {
                    notifications.succes("Cahier journal enregistré.");
                    message.set("Cahier journal enregistré.".into());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    let geste = move |viser: bool| {
        let Some(id) = page_id else { return };
        en_cours.set(true);
        spawn_local(async move {
            let r = if viser {
                session::client().viser_cahier_journal_ecole(id).await
            } else {
                session::client().rouvrir_cahier_journal_ecole(id).await
            };
            match r {
                Ok(_) => {
                    message.set(
                        if viser {
                            "Page visée."
                        } else {
                            "Page rouverte."
                        }
                        .into(),
                    );
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };
    let reprendre = Callback::new(move |_| {
        en_cours.set(true);
        spawn_local(async move {
            let Some(avant) = jour.checked_sub_days(chrono::Days::new(7)) else {
                return;
            };
            match session::client().cahier_journal_ecole(classe, avant).await {
                Ok(Some(p)) if !p.entrees.is_empty() => {
                    let vues: Vec<EntreeVue> = p
                        .entrees
                        .into_iter()
                        .map(|e| {
                            let id = prochain.get_value();
                            prochain.set_value(id.saturating_add(1));
                            EntreeVue {
                                id,
                                demi: RwSignal::new(e.demi_journee),
                                domaine: RwSignal::new(e.domaine),
                                contenu: RwSignal::new(e.contenu),
                            }
                        })
                        .collect();
                    entrees.update(|v| v.extend(vues));
                    message.set("Entrées reprises : relisez puis enregistrez.".into());
                }
                Ok(_) => erreur.set(Some(
                    "Aucune page à reprendre le même jour de la semaine précédente.".into(),
                )),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    let demis = vec![
        ("matin".to_string(), "Matin".to_string()),
        ("apres_midi".to_string(), "Après-midi".to_string()),
    ];

    view! {
        <Annonce message=Signal::derive(move || message.get())/>
        <p>
            {if visee {
                view! { <Badge libelle="Visée par la direction" ton=TonEtat::Ok/> }.into_any()
            } else {
                view! { <Badge libelle="Non visée" ton=TonEtat::Avertissement/> }.into_any()
            }}
        </p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <For
            each=move || entrees.get()
            key=|e| e.id
            children=move |e| {
                let i = e.id;
                let demis = demis.clone();
                view! {
                    <div class="ui-carte">
                        <Selection id=format!("cj-demi-{i}") libelle="Demi-journée" valeur=e.demi options=demis desactive=visee/>
                        <Selection id=format!("cj-dom-{i}") libelle="Domaine" valeur=e.domaine options=options_domaines() desactive=visee/>
                        <ZoneTexte id=format!("cj-txt-{i}") libelle="Contenu de la séance" valeur=e.contenu desactive=visee/>
                        {(!visee).then(|| view! {
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| entrees.update(|v| v.retain(|x| x.id != i)))>
                                "Retirer"
                            </Bouton>
                        })}
                    </div>
                }
            }
        />
        <div class="ui-barre-filtres">
            {(!visee).then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=ajouter>"Ajouter une entrée"</Bouton>
                <Bouton variante=Variante::Discret en_cours=en_cours on_click=reprendre>"Reprendre la semaine précédente"</Bouton>
                <Bouton en_cours=en_cours on_click=enregistrer>"Enregistrer"</Bouton>
            })}
            {page_id.filter(|_| peut_viser).map(|_| if visee {
                view! { <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| geste(false))>"Rouvrir la page"</Bouton> }.into_any()
            } else {
                view! { <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| geste(true))>"Viser la page"</Bouton> }.into_any()
            })}
        </div>
    }
}

// ───────────────────────────── Livret ─────────────────────────────

#[component]
pub fn PageLivretEcole() -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes_ecole(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let periode = RwSignal::new("T1".to_string());
    let eleve = RwSignal::new(String::new());
    let eleves = RwSignal::new(Vec::<EleveClasseApi>::new());
    let annee = RwSignal::new(None::<Uuid>);
    let cible = RwSignal::new(None::<(Uuid, Uuid, String)>);

    let charger_classe = Callback::new(move |_| {
        let Ok(id) = Uuid::parse_str(&classe.get_untracked()) else {
            return;
        };
        spawn_local(async move {
            if let Ok(d) = session::client().classe(id, aujourdhui()).await {
                annee.set(Some(d.classe.annee_id));
                eleve.set(
                    d.eleves
                        .first()
                        .map(|e| e.id.to_string())
                        .unwrap_or_default(),
                );
                eleves.set(d.eleves);
            }
        });
    });
    let livret = LocalResource::new(move || {
        let c = cible.get();
        async move {
            match c {
                None => None,
                Some((a, e, p)) => Some(
                    session::client()
                        .livret_ecole(a, e, &p)
                        .await
                        .map(|l| (a, l)),
                ),
            }
        }
    });
    let ouvrir = Callback::new(move |_| {
        if let (Some(a), Ok(e)) = (
            annee.get_untracked(),
            Uuid::parse_str(&eleve.get_untracked()),
        ) {
            cible.set(Some((a, e, periode.get_untracked())));
        }
    });
    let periodes: Vec<(String, String)> = PERIODES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();

    view! {
        <Title text="Livret scolaire"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Livret scolaire".to_string()
            sous_titre="Positionnement par domaine et appréciation de la période, visa du directeur.".to_string()
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe" message="Aucune classe ne vous est rattachée."/> }.into_any(),
            Some(Ok(l)) => {
                if classe.get_untracked().is_empty() {
                    classe.set(l[0].id.to_string());
                    charger_classe.run(());
                }
                view! {
                    <div class="ui-barre-filtres">
                        <Selection id="lv-classe" libelle="Classe" valeur=classe options=options_classes(&l)/>
                        <Bouton variante=Variante::Secondaire on_click=charger_classe>"Charger les élèves"</Bouton>
                    </div>
                }.into_any()
            }
        }}
        {move || {
            let opts: Vec<(String, String)> = eleves
                .get()
                .iter()
                .map(|e| (e.id.to_string(), format!("{} {}", e.nom.to_uppercase(), e.prenom)))
                .collect();
            (!opts.is_empty()).then(|| view! {
                <div class="ui-barre-filtres">
                    <Selection id="lv-eleve" libelle="Élève" valeur=eleve options=opts/>
                    <Selection id="lv-periode" libelle="Période" valeur=periode options=periodes.clone()/>
                    <Bouton on_click=ouvrir>"Ouvrir le livret"</Bouton>
                </div>
            })
        }}
        {move || match livret.get() {
            None | Some(None) => ().into_any(),
            Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| livret.refetch())/> }.into_any(),
            Some(Some(Ok((a, l)))) => view! { <FicheLivret annee=a livret=l recharger=Callback::new(move |_| livret.refetch())/> }.into_any(),
        }}
    }
}

#[component]
fn FicheLivret(annee: Uuid, livret: LivretPeriodeApi, recharger: Callback<()>) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let vise = livret.vise;
    let peut_viser = livret.peut_viser;
    let eleve = livret.eleve_id;
    let periode = livret.periode.clone();
    let choix: Vec<(String, RwSignal<String>)> = livret
        .domaines_attendus
        .iter()
        .map(|d| (d.clone(), RwSignal::new(maitrise_de(&livret, d))))
        .collect();
    let choix = StoredValue::new(choix);
    let appreciation = RwSignal::new(livret.appreciation.clone().unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let niveaux: Vec<(String, String)> =
        std::iter::once((String::new(), "Non positionné".to_string()))
            .chain(
                MAITRISES
                    .iter()
                    .map(|(c, l)| (c.to_string(), l.to_string())),
            )
            .collect();

    let p1 = periode.clone();
    let enregistrer = Callback::new(move |_| {
        let sel: Vec<(String, String)> = choix.with_value(|c| {
            c.iter()
                .map(|(d, s)| (d.clone(), s.get_untracked()))
                .collect()
        });
        let positions = positions_a_envoyer(&sel);
        let texte = appreciation.get_untracked();
        if !texte.trim().is_empty() && !appreciation_valide(&texte) {
            erreur.set(Some("Appréciation : 600 caractères au plus.".into()));
            return;
        }
        erreur.set(None);
        en_cours.set(true);
        let p = p1.clone();
        spawn_local(async move {
            let mut r = Ok(());
            if !positions.is_empty() {
                r = session::client()
                    .positionner_livret_ecole(annee, eleve, &p, &positions)
                    .await
                    .map(|_| ());
            }
            if r.is_ok() && appreciation_valide(&texte) {
                r = session::client()
                    .apprecier_livret_ecole(annee, eleve, &p, texte.trim())
                    .await
                    .map(|_| ());
            }
            match r {
                Ok(()) => {
                    notifications.succes("Livret enregistré.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });
    let p2 = periode.clone();
    let geste = Callback::new(move |_| {
        en_cours.set(true);
        let p = p2.clone();
        spawn_local(async move {
            match session::client()
                .viser_livret_ecole(annee, eleve, &p, !vise)
                .await
            {
                Ok(_) => recharger.run(()),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    });

    view! {
        <p>
            {if vise {
                view! { <Badge libelle="Livret visé" ton=TonEtat::Ok/> }.into_any()
            } else {
                view! { <Badge libelle="Livret non visé" ton=TonEtat::Avertissement/> }.into_any()
            }}
        </p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {choix
            .get_value()
            .into_iter()
            .map(|(d, s)| {
                view! {
                    <Selection
                        id=format!("lv-dom-{d}")
                        libelle=libelle_domaine(&d)
                        valeur=s
                        options=niveaux.clone()
                        desactive=vise
                    />
                }
            })
            .collect_view()}
        <ZoneTexte id="lv-appreciation" libelle="Appréciation de la période" valeur=appreciation desactive=vise/>
        <div class="ui-barre-filtres">
            {(!vise).then(|| view! { <Bouton en_cours=en_cours on_click=enregistrer>"Enregistrer"</Bouton> })}
            {peut_viser.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=geste>
                    {if vise { "Rouvrir le livret" } else { "Viser le livret" }}
                </Bouton>
            })}
        </div>
        {vise.then(|| view! {
            <p><a href=ent_web_api::lien_livret_ecole_pdf(annee, eleve, &periode) target="_blank" rel="external noopener noreferrer">"Cette période en PDF (nouvel onglet)"</a></p>
        })}
    }
}

// ───────────────────────────── ONDE et commune ─────────────────────────────

#[component]
pub fn PageCommuneOnde() -> impl IntoView {
    let ecoles = LocalResource::new(|| async { session::client().ecoles().await });
    let site = RwSignal::new(String::new());
    let nature = RwSignal::new("effectifs".to_string());
    let au = RwSignal::new(aujourdhui().to_string());
    let du = RwSignal::new(debut_annee_scolaire(aujourdhui()).to_string());
    let onde = RwSignal::new(None::<Result<ent_web_api::ExportOndeApi, String>>);
    let commune = RwSignal::new(None::<Result<ent_web_api::ListeCommuneApi, String>>);
    let lancer = move |vers_onde: bool| {
        let (Ok(s), Ok(j)) = (
            Uuid::parse_str(&site.get_untracked()),
            NaiveDate::parse_from_str(&au.get_untracked(), "%Y-%m-%d"),
        ) else {
            if vers_onde {
                onde.set(Some(Err("Choisissez le site et la date.".to_string())));
            } else {
                commune.set(Some(Err("Choisissez le site et la date.".to_string())));
            }
            return;
        };
        let n = nature.get_untracked();
        let Ok(debut) = NaiveDate::parse_from_str(&du.get_untracked(), "%Y-%m-%d") else {
            onde.set(Some(Err("Indiquez la date de début.".to_string())));
            return;
        };
        spawn_local(async move {
            if vers_onde {
                onde.set(Some(
                    session::client()
                        .export_onde_ecole(s, &n, debut, j)
                        .await
                        .map_err(message_echec),
                ));
            } else {
                commune.set(Some(
                    session::client()
                        .liste_commune_ecole(s, j)
                        .await
                        .map_err(message_echec),
                ));
            }
        });
    };
    let natures: Vec<(String, String)> = ["effectifs", "admissions", "radiations"]
        .iter()
        .map(|n| (n.to_string(), libelle_nature_onde(n).to_string()))
        .collect();
    view! {
        <Title text="ONDE et commune"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="ONDE et liste communale".to_string()
            sous_titre="Exports tableur de l'école : base ONDE (en attendant le dépôt) et liste à destination de la commune.".to_string()
        />
        {move || match ecoles.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des écoles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecoles.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune école" message="Aucun site de l'établissement n'est déclaré comme école."/> }.into_any(),
            Some(Ok(l)) => {
                if site.get_untracked().is_empty() {
                    site.set(l[0].site_id.to_string());
                }
                let opts: Vec<(String, String)> = l
                    .iter()
                    .map(|e| (e.site_id.to_string(), format!("{} {}", super::modele::libelle_type(&e.type_ecole), super::modele::libelle_uai(e))))
                    .collect();
                view! {
                    <div class="ui-barre-filtres">
                        <Selection id="on-site" libelle="École" valeur=site options=opts/>
                        <Selection id="on-nature" libelle="Nature de l'export ONDE" valeur=nature options=natures.clone()/>
                        <ChampTexte id="on-du" libelle="Mouvements depuis le" valeur=du genre="date"/>
                        <ChampTexte id="on-au" libelle="À la date du" valeur=au genre="date"/>
                    </div>
                    <div class="ui-barre-filtres">
                        <Bouton on_click=Callback::new(move |_| lancer(true))>"Contrôler l'export ONDE"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(false))>"Préparer la liste communale"</Bouton>
                    </div>
                }.into_any()
            }
        }}
        <JournalOnde site=site/>
        <Convention site=site/>
        {move || onde.get().map(|r| match r {
            Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
            Ok(e) => view! {
                <h2 class="ui-titre-section">{format!("ONDE — {} ({} ligne{})", libelle_nature_onde(&e.nature), e.nb_lignes, if e.nb_lignes > 1 { "s" } else { "" })}</h2>
                <p>{format!("Effectifs par niveau : {}", e.effectifs_niveaux.iter().map(|(n, k)| format!("{n} : {k}")).collect::<Vec<_>>().join(", "))}</p>
                {if e.anomalies.is_empty() {
                    view! { <Badge libelle="Aucune anomalie" ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! {
                        <Alerte niveau=Niveau::Avertissement titre=format!("{} anomalie(s) à corriger avant l'export", e.anomalies.len())>
                            <ul>
                                {e.anomalies.iter().map(|a| view! { <li>{format!("Ligne {} : {}", a.ligne, libelle_anomalie_onde(&a.code))}</li> }).collect_view()}
                            </ul>
                        </Alerte>
                    }.into_any()
                }}
                <TelechargerCsv nom=format!("onde-{}.csv", e.nature) contenu=e.csv.clone()/>
                <textarea class="ui-champ__controle" readonly rows="8" aria-label="Contenu du tableur ONDE">{e.csv}</textarea>
            }.into_any(),
        })}
        {move || commune.get().map(|r| match r {
            Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
            Ok(c) => view! {
                <h2 class="ui-titre-section">{format!("Liste communale ({} ligne{})", c.nb_lignes, if c.nb_lignes > 1 { "s" } else { "" })}</h2>
                <TelechargerCsv nom="liste-communale.csv".to_string() contenu=c.csv.clone()/>
                <textarea class="ui-champ__controle" readonly rows="8" aria-label="Contenu de la liste communale">{c.csv}</textarea>
            }.into_any(),
        })}
    }
}

/// Journal des exports ONDE de l'école choisie (E50-4) : qui, quand, quoi.
#[component]
fn JournalOnde(site: RwSignal<String>) -> impl IntoView {
    let journal = LocalResource::new(move || {
        let s = Uuid::parse_str(&site.get()).ok();
        async move {
            match s {
                Some(s) => session::client().journal_onde_ecole(s).await.ok(),
                None => None,
            }
        }
    });
    view! {
        <h2 class="ui-titre-section">"Exports déjà faits"</h2>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| journal.refetch())>"Actualiser le journal"</Bouton>
        {move || journal.get().flatten().map(|l| {
            if l.is_empty() {
                return view! { <p>"Aucun export pour cette école."</p> }.into_any();
            }
            let lignes = l.iter().map(ligne_journal_onde).collect::<Vec<_>>();
            view! { <ul>{lignes.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul> }.into_any()
        })}
    }
}

fn ligne_journal_onde(v: &serde_json::Value) -> String {
    let texte = |c: &str| v[c].as_str().unwrap_or_default().to_string();
    format!(
        "{} : {}, du {} au {}, {} ligne(s), {} anomalie(s), par {}",
        texte("cree_le").get(..10).unwrap_or_default(),
        libelle_nature_onde(&texte("nature")),
        texte("du"),
        texte("au"),
        v["nb_lignes"].as_i64().unwrap_or(0),
        v["nb_anomalies"].as_i64().unwrap_or(0),
        v["par_nom"].as_str().unwrap_or("compte non affiché"),
    )
}

/// Enregistre le tableur affiché sur le poste (E50-4 : plus de recopie depuis la zone de texte).
#[component]
fn TelechargerCsv(nom: String, contenu: String) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let telecharger = move |_| {
        erreur.set(
            crate::noyau::telechargement::enregistrer_telechargement(
                &nom,
                "text/csv;charset=utf-8",
                contenu.as_bytes(),
            )
            .err(),
        );
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(telecharger)>"Télécharger le tableur"</Bouton>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Convention avec la commune de l'école choisie : sans convention active, la liste communale est refusée.
#[component]
fn Convention(site: RwSignal<String>) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let convention = LocalResource::new(move || {
        let s = Uuid::parse_str(&site.get()).ok();
        async move {
            match s {
                None => None,
                Some(s) => Some((s, session::client().convention_commune_ecole(s).await)),
            }
        }
    });
    let libelle = RwSignal::new(String::new());
    let naissance = RwSignal::new(false);
    let regime = RwSignal::new(false);
    let cantine = RwSignal::new(false);
    let periscolaire = RwSignal::new(false);
    let actif = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    view! {
        {move || match convention.get() {
            None | Some(None) => ().into_any(),
            Some(Some((_, Err(e)))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| convention.refetch())/> }.into_any(),
            Some(Some((s, Ok(c)))) => {
                libelle.set(c.as_ref().map(|c| c.libelle.clone()).unwrap_or_default());
                naissance.set(c.as_ref().is_some_and(|c| c.avec_naissance));
                regime.set(c.as_ref().is_some_and(|c| c.avec_regime));
                cantine.set(c.as_ref().is_some_and(|c| c.avec_cantine));
                periscolaire.set(c.as_ref().is_some_and(|c| c.avec_periscolaire));
                actif.set(c.as_ref().is_none_or(|c| c.actif));
                let posee = c.is_some();
                let enregistrer = Callback::new(move |_| {
                    let texte = libelle.get_untracked().trim().to_string();
                    if texte.is_empty() {
                        erreur.set(Some("Indiquez le libellé de la convention (nom de la commune, date).".into()));
                        return;
                    }
                    erreur.set(None);
                    en_cours.set(true);
                    let corps = ent_web_api::ConventionCommuneApi {
                        id: None,
                        site_id: s,
                        libelle: texte,
                        avec_naissance: naissance.get_untracked(),
                        avec_regime: regime.get_untracked(),
                        avec_cantine: cantine.get_untracked(),
                        avec_periscolaire: periscolaire.get_untracked(),
                        actif: actif.get_untracked(),
                    };
                    spawn_local(async move {
                        match session::client().poser_convention_commune_ecole(&corps).await {
                            Ok(_) => {
                                notifications.succes("Convention enregistrée.");
                                convention.refetch();
                            }
                            Err(e) => erreur.set(Some(message_echec(e))),
                        }
                        en_cours.set(false);
                    });
                });
                view! {
                    <section class="ui-carte">
                        <h2 class="ui-titre-section">"Convention avec la commune"</h2>
                        {(!posee).then(|| view! { <p>"Aucune convention : la liste communale reste refusée tant qu'elle n'est pas enregistrée."</p> })}
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <ChampTexte id="co-libelle" libelle="Libellé (commune, date)" valeur=libelle/>
                        <Case id="co-naissance" libelle="Transmettre la date de naissance" coche=naissance/>
                        <Case id="co-regime" libelle="Transmettre le régime (cantine)" coche=regime/>
                        <Case id="co-cantine" libelle="Transmettre les jours de cantine" coche=cantine/>
                        <Case id="co-peri" libelle="Transmettre les activités périscolaires" coche=periscolaire/>
                        <Case id="co-actif" libelle="Convention en cours" coche=actif/>
                        <Bouton en_cours=en_cours on_click=enregistrer>"Enregistrer la convention"</Bouton>
                    </section>
                }.into_any()
            }
        }}
    }
}
