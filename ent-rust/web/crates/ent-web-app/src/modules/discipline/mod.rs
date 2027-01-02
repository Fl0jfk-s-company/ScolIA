//! **Discipline : incidents** (socle 13, lot D1 ; `13_DISCIPLINE.md` §7 à §9, §15, §21).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Déclarer un incident, suivre mes déclarations, rendre mes rapports | `/web/discipline/declarer` | tout personnel (`incidents.declarer`) |
//! | File de traitement | `/web/discipline` | `discipline.incidents.traiter` |
//! | Fiche d'un incident (personnes, suites, texte famille, clôture) | `/web/discipline/incidents/:id` | traitement ; le déclarant voit une vue réduite |
//!
//! Règles d'écran : le déclarant ne voit que l'état et la suite **en un mot** (R-DS21) ; le serveur décide des
//! droits, des suites admises et des transitions, l'écran affiche son refus tel quel ; aucune page n'est bloquée
//! côté client sur l'absence d'un droit (le serveur répond 403, `ErreurChargement` l'affiche) ; les boutons
//! d'écriture suivent le moteur de droits. Le texte interne ne part jamais aux familles : le texte famille est un
//! autre champ, rédigé et validé.

pub mod accueil;
pub mod catalogue;
pub mod commission;
pub mod conseil;
pub mod conseil_seance;
pub mod conseil_suites;
mod creation_retenues;
pub mod effacement;
pub mod execution;
pub mod famille;
pub mod fiche;
pub mod harcelement;
pub mod modele;
pub mod modele_d10;
pub mod modele_d2;
pub mod modele_d3;
pub mod modele_d4;
pub mod modele_d8;
pub mod modele_d9;
pub mod pilotage;
pub mod procedure_actions;
pub mod procedure_complements;
pub mod procedures;
pub mod punitions;
pub mod quotidien;
pub mod remises;
pub mod retenues;
pub mod suivis;
pub mod vigilance;

pub use catalogue::PageCatalogueDiscipline;
use ent_web_api::discipline_types::{
    CategorieFaitDto, IncidentDeclareDto, LigneFileDto, RapportAttenduDto, RetourDeclarantDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, GroupeChoix, LienBouton, Niveau,
    Selection, Squelette, Statistique, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::droits::Role;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;
use modele::{
    ajouter_personne, compteurs, corps_declaration, est_ouvert, file_affichee,
    libelle_alerte_contenu, libelle_etat, libelle_gravite, libelle_lieu, libelle_role, lien_fiche,
    phrase_suites, rapport_recevable, reste, ton_gravite, CiblePersonne, FiltreFile,
    PersonneSaisie, SaisieDeclaration, EXTERNE_MAX, FAITS_MAX, GRAVITES, LIEUX, MESURES_MAX,
    PRECISIONS, ROLES,
};

pub use accueil::PageAccueil;
pub use commission::{PageCommission, PageSeanceCommission};
pub use conseil::{PageConseil, PageMembresConseil, PagePlanifierSeance};
pub use conseil_seance::PageSeanceConseil;
pub use conseil_suites::{PageDossierMembre, PageProcedureConseil, PageRecoursSanction};
pub use effacement::{
    PageContestationsFaits, PageDossierDroits, PageEffacement, PageEffacementFamille,
    PageSanctionExterne,
};
pub use execution::{PageExecution, PageExecutionSanction};
pub use famille::PageProcedureFamille;
pub use fiche::PageIncident;
pub use harcelement::{PageHarcelement, PageSignaler, PageSituation};
pub use pilotage::{PagePilotage, PageSyntheseConseil};
pub use procedures::{PageProcedure, PageProcedures};
pub use punitions::{PageASuivre, PageDonnerPunition, PageMesPunitions};
pub use quotidien::{PageConfiscations, PageContestations, PageExclusions, PageObservations};
pub use remises::{PageRemises, PageSaisines};
pub use retenues::{PagePlanningRetenues, PageSeanceRetenue};
pub use suivis::{PageSuivi, PageSuivis};
pub use vigilance::PageVigilance;

fn ton(code: &str) -> TonEtat {
    match ton_gravite(code) {
        "mal" => TonEtat::Mal,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "declare" => TonEtat::Avertissement,
        "pris_en_charge" => TonEtat::Info,
        "clos" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

/// La personne connectée a le profil direction (affichage seulement : le serveur revérifie).
fn est_direction() -> Signal<bool> {
    a_le_profil(Role::Direction)
}

/// Gestes que le serveur réserve à la direction : un bouton qu'il refuserait ne s'affiche pas.
#[component]
fn ReserveDirection(children: ChildrenFn) -> impl IntoView {
    let direction = est_direction();
    view! { <Show when=move || direction.get()>{children()}</Show> }
}

/// La personne connectée a ce profil (affichage seulement).
fn a_le_profil(role: Role) -> Signal<bool> {
    let ctx = session::use_session();
    Signal::derive(move || {
        ctx.securite.with(|s| {
            s.as_ref()
                .is_some_and(|m| Role::depuis(&m.role) == Some(role))
        })
    })
}

/// Identifiant de la personne connectée (auteur, référent, responsable).
fn moi_id() -> Signal<Option<Uuid>> {
    let ctx = session::use_session();
    Signal::derive(move || ctx.securite.with(|s| s.as_ref().map(|m| m.user_id)))
}

/// Plafond d'affichage de la file : au-delà, on le dit et on invite à filtrer.
const LIGNES_MAX: usize = 200;

// ═══════════════════════════════════ Déclarer (tout personnel) ═══════════════════════════════════

#[component]
pub fn PageDeclarerIncident() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let recu = RwSignal::new(None::<IncidentDeclareDto>);
    let miennes = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_mes_declarations().await }
    });
    let rapports = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_rapports_a_rendre().await }
    });
    view! {
        <Title text="Déclarer un incident"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Déclarer un incident".to_string()
            sous_titre="Décrivez ce que vous avez vu ou entendu, sans interprétation. La vie scolaire prend le relais : vous serez informé de l'avancement, en un mot.".to_string()
        />
        <conseil_suites::MesSeancesConseil/>
        {move || recu.get().map(|d| view! { <AccuseDeclaration d=d/> })}
        <FormulaireDeclaration version=version recu=recu/>
        <section class="classe-section" aria-labelledby="dis-rapports">
            <h2 id="dis-rapports">"Rapports qu'on m'a demandés"</h2>
            {move || match rapports.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des rapports attendus…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rapports.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun rapport attendu" message="Personne ne vous a demandé de rapport."/>
                }.into_any(),
                Some(Ok(l)) => view! { <RapportsARendre lignes=l version=version/> }.into_any(),
            }}
        </section>
        <section class="classe-section" aria-labelledby="dis-miennes">
            <h2 id="dis-miennes">"Mes déclarations"</h2>
            {move || match miennes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de vos déclarations…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| miennes.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune déclaration" message="Vous n'avez déclaré aucun incident."/>
                }.into_any(),
                Some(Ok(l)) => view! { <MesDeclarations lignes=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn AccuseDeclaration(d: IncidentDeclareDto) -> impl IntoView {
    view! {
        <Alerte niveau=Niveau::Succes titre=format!("Incident {} déclaré", d.numero)>
            <p>"Gardez ce numéro : c'est celui que la vie scolaire utilisera avec vous."</p>
            {(d.gravite == "immediate").then(|| view! { <p>"La direction est prévenue tout de suite."</p> })}
            {d.engagement_obligatoire.then(|| view! {
                <p>"Les faits relèvent d'une procédure obligatoire : la direction les traitera."</p>
            })}
            {d.fait_constate.then(|| view! {
                <p>"Un élève cité n'est pas dans vos cours : vous ne verrez que l'état du traitement."</p>
            })}
        </Alerte>
        {d.alertes_texte_interne.iter().map(|a| view! {
            <Alerte niveau=Niveau::Avertissement titre=libelle_alerte_contenu(a).to_string()/>
        }).collect_view()}
    }
}

#[component]
fn FormulaireDeclaration(
    version: RwSignal<u32>,
    recu: RwSignal<Option<IncidentDeclareDto>>,
) -> impl IntoView {
    // Chaque déclaration réussie recrée le formulaire : plus rien de la précédente ne reste coché ni saisi.
    let remise = RwSignal::new(0u32);
    let categories =
        LocalResource::new(|| async { session::client().discipline_categories().await });
    view! {
        {move || {
            let _ = remise.get();
            view! {
                <Formulaire categories=categories version=version recu=recu remise=remise/>
            }
        }}
    }
}

#[component]
fn Formulaire(
    categories: LocalResource<Result<Vec<CategorieFaitDto>, ent_web_api::ApiError>>,
    version: RwSignal<u32>,
    recu: RwSignal<Option<IncidentDeclareDto>>,
    remise: RwSignal<u32>,
) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let precision = RwSignal::new("heure".to_string());
    // Venu du CDI (CDI-201) : le lieu est déjà rempli, et reste modifiable.
    let depuis_cdi = use_query_map().with_untracked(|q| q.get("lieu").as_deref() == Some("cdi"));
    let lieu = RwSignal::new(if depuis_cdi { "autre" } else { "salle" }.to_string());
    let lieu_texte = RwSignal::new(if depuis_cdi { "CDI" } else { "" }.to_string());
    let faits = RwSignal::new(String::new());
    let mesures = RwSignal::new(String::new());
    let gravite = RwSignal::new("ordinaire".to_string());
    let choix_categories = RwSignal::new(Vec::<Uuid>::new());
    let personnes = RwSignal::new(Vec::<PersonneSaisie>::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));

    // La date du jour est posée après l'hydratation, jamais dans le HTML du serveur.
    Effect::new(move |_| {
        if date.get_untracked().is_empty() {
            date.set(
                crate::noyau::temps::aujourdhui()
                    .format("%Y-%m-%d")
                    .to_string(),
            );
        }
    });

    let envoyer = move |_| {
        let saisie = SaisieDeclaration {
            date: date.get(),
            heure: heure.get(),
            precision: precision.get(),
            lieu_type: lieu.get(),
            lieu_texte: lieu_texte.get(),
            faits: faits.get(),
            mesures: mesures.get(),
            gravite: gravite.get(),
            categories: choix_categories.get(),
            personnes: personnes.get(),
        };
        let corps = match corps_declaration(&saisie) {
            Ok(c) => c,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        ecriture.lancer(async move {
            session::client()
                .discipline_declarer(&corps)
                .await
                .map(|d| {
                    let message = format!("Incident {} déclaré.", d.numero);
                    recu.set(Some(d));
                    remise.update(|n| *n += 1);
                    message
                })
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section" aria-labelledby="dis-quand">
            <h2 id="dis-quand">"Quand et où ?"</h2>
            <div class="dis-ligne">
                <ChampTexte id="dis-date".to_string() libelle="Jour".to_string() valeur=date genre="date" requis=true/>
                <ChampTexte id="dis-heure".to_string() libelle="Heure (facultatif)".to_string() valeur=heure genre="time"
                    aide="Sans heure, le fait est placé à midi (ou maintenant si midi n'est pas passé).".to_string()/>
                <Selection id="dis-precision".to_string() libelle="Précision de l'heure".to_string() valeur=precision
                    options=PRECISIONS.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
            </div>
            <div class="dis-ligne">
                <Selection id="dis-lieu".to_string() libelle="Lieu".to_string() valeur=lieu
                    options=LIEUX.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
                <ChampTexte id="dis-lieu-texte".to_string() libelle="Précision du lieu (facultatif)".to_string()
                    valeur=lieu_texte placeholder="Salle 204, bâtiment B".to_string()/>
            </div>
        </section>
        <section class="classe-section" aria-labelledby="dis-faits-titre">
            <h2 id="dis-faits-titre">"Que s'est-il passé ?"</h2>
            <ZoneTexte id="dis-faits".to_string() libelle="Les faits".to_string() valeur=faits requis=true
                aide="Ce que vous avez vu ou entendu, dans l'ordre. Ce récit reste interne : il n'est jamais montré aux familles.".to_string()/>
            <p class="texte-attenue" aria-live="polite">
                {move || {
                    let r = reste(&faits.get(), FAITS_MAX);
                    if r < 500 { format!("{r} caractères restants.") } else { String::new() }
                }}
            </p>
            <ZoneTexte id="dis-mesures".to_string() libelle="Mesures déjà prises (facultatif)".to_string() valeur=mesures
                aide=format!("Par exemple : élève séparé des autres, infirmerie, parents appelés ({MESURES_MAX} caractères au plus).")/>
            <GroupeChoix nom="dis-gravite".to_string() legende="Gravité".to_string() valeur=gravite
                options=GRAVITES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()/>
            {move || match categories.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des catégories…"/> }.into_any(),
                // Catégories illisibles pour ce profil : la déclaration reste possible sans.
                Some(Err(_)) => ().into_any(),
                Some(Ok(l)) => view! { <ChoixCategories categories=l choix=choix_categories/> }.into_any(),
            }}
        </section>
        <section class="classe-section" aria-labelledby="dis-qui">
            <h2 id="dis-qui">"Qui est concerné ?"</h2>
            <PersonnesConcernees personnes=personnes/>
        </section>
        <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(envoyer)>
            "Déclarer l'incident"
        </Bouton>
    }
}

#[component]
fn ChoixCategories(categories: Vec<CategorieFaitDto>, choix: RwSignal<Vec<Uuid>>) -> impl IntoView {
    let actives: Vec<CategorieFaitDto> = categories.into_iter().filter(|c| c.actif).collect();
    if actives.is_empty() {
        return ().into_any();
    }
    view! {
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Nature des faits (six au plus)"</legend>
            {actives.into_iter().map(|c| {
                let coche = RwSignal::new(false);
                let id = c.id;
                Effect::new(move |_| {
                    let voulue = coche.get();
                    choix.update(|l| {
                        l.retain(|x| *x != id);
                        if voulue {
                            l.push(id);
                        }
                    });
                });
                view! { <Case id=format!("dis-cat-{id}") libelle=c.libelle.clone() coche=coche/> }
            }).collect_view()}
        </fieldset>
    }
    .into_any()
}

#[component]
fn PersonnesConcernees(personnes: RwSignal<Vec<PersonneSaisie>>) -> impl IntoView {
    let role = RwSignal::new("auteur_presume".to_string());
    let externe = RwSignal::new(String::new());
    let cle = RwSignal::new(0u32);
    let erreur = RwSignal::new(None::<String>);

    let ajouter = move |cible: CiblePersonne| {
        let n = cle.get_untracked() + 1;
        let mut liste = personnes.get_untracked();
        match ajouter_personne(&mut liste, n, cible, &role.get_untracked()) {
            Ok(()) => {
                cle.set(n);
                personnes.set(liste);
                erreur.set(None);
            }
            Err(m) => erreur.set(Some(m.to_string())),
        }
    };
    let ajouter_eleve = ajouter;
    let ajouter_externe = ajouter;

    view! {
        <ul class="dis-personnes" aria-label="Personnes citées">
            <For each=move || personnes.get() key=|p| p.cle let:p>
                <LignePersonne p=p personnes=personnes/>
            </For>
        </ul>
        {move || personnes.with(Vec::is_empty).then(|| view! {
            <p class="texte-attenue">"Aucune personne citée pour l'instant : au moins un élève est nécessaire."</p>
        })}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Selection id="dis-role".to_string() libelle="Rôle de la prochaine personne ajoutée".to_string() valeur=role
            options=ROLES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect()
            aide="Un doute ? Choisissez « Impliqué » : la vie scolaire qualifiera.".to_string()/>
        <RechercheEleve id="dis-eleve".to_string() libelle="Chercher un élève (nom ou prénom)".to_string()
            action="Citer l'élève".to_string()
            on_choisir=Callback::new(move |(id, libelle): (Uuid, String)| ajouter_eleve(CiblePersonne::Eleve(id, libelle)))/>
        <div class="dis-ligne">
            <ChampTexte id="dis-externe".to_string() libelle="Personne extérieure à l'établissement".to_string()
                valeur=externe placeholder="Un parent d'élève, un passant…".to_string()
                aide=format!("Décrivez-la en {EXTERNE_MAX} caractères au plus, sans état civil.")/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                ajouter_externe(CiblePersonne::Externe(externe.get_untracked()));
                if erreur.get_untracked().is_none() {
                    externe.set(String::new());
                }
            })>"Citer cette personne"</Bouton>
        </div>
    }
}

#[component]
fn LignePersonne(p: PersonneSaisie, personnes: RwSignal<Vec<PersonneSaisie>>) -> impl IntoView {
    let cle = p.cle;
    let temoin = p.role == "temoin";
    let anonyme = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    // Le motif d'anonymat n'est envoyé que si la case est cochée.
    Effect::new(move |_| {
        let valeur = if anonyme.get() {
            motif.get()
        } else {
            String::new()
        };
        personnes.update(|l| {
            if let Some(x) = l.iter_mut().find(|x| x.cle == cle) {
                if x.anonymat_motif != valeur {
                    x.anonymat_motif = valeur;
                }
            }
        });
    });
    let designation = p.designation();
    let role_libelle = libelle_role(&p.role);
    let libelle_retrait = format!("Retirer {designation} de la déclaration");
    view! {
        <li class="dis-personne">
            <span><strong>{designation}</strong>" — "{role_libelle}</span>
            <Bouton variante=Variante::Discret libelle_accessible=libelle_retrait
                on_click=Callback::new(move |_| personnes.update(|l| l.retain(|x| x.cle != cle)))>
                "Retirer"
            </Bouton>
            {temoin.then(|| view! {
                <Case id=format!("dis-anonyme-{cle}")
                    libelle="Ne pas faire apparaître ce témoin auprès des familles".to_string() coche=anonyme/>
                {move || anonyme.get().then(|| view! {
                    <ChampTexte id=format!("dis-anonyme-motif-{cle}") libelle="Pourquoi ?".to_string() valeur=motif requis=true
                        aide="Ce motif est conservé ; la direction le verra.".to_string()/>
                })}
            })}
        </li>
    }
}

#[component]
fn MesDeclarations(lignes: Vec<RetourDeclarantDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau">
            <caption class="ui-sr">"Mes déclarations : numéro, date, état, suite donnée"</caption>
            <thead>
                <tr>
                    <th scope="col">"Incident"</th>
                    <th scope="col">"Survenu le"</th>
                    <th scope="col">"Avancement"</th>
                    <th scope="col">"Suite"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|r| {
                    let id = r.incident_id;
                    view! {
                        <tr>
                            <th scope="row"><a href=lien_fiche(id)>{r.numero.clone()}</a></th>
                            <td>{date_heure_paris(r.survenu_le)}</td>
                            <td><Badge libelle=r.etat_libelle.clone() ton=ton_etat(&r.etat)/></td>
                            <td>{phrase_suites(&r.suites)}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn RapportsARendre(lignes: Vec<RapportAttenduDto>, version: RwSignal<u32>) -> impl IntoView {
    view! {
        <ul class="dis-rapports">
            {lignes.into_iter().map(|r| view! { <RapportARendre r=r version=version/> }).collect_view()}
        </ul>
    }
}

#[component]
fn RapportARendre(r: RapportAttenduDto, version: RwSignal<u32>) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let id = r.id;
    let envoyer = move |_| {
        if let Err(m) = rapport_recevable(&texte.get()) {
            ecriture.erreur.set(Some(m.to_string()));
            return;
        }
        let t = texte.get().trim().to_string();
        ecriture.lancer(async move {
            session::client()
                .discipline_rendre_rapport(id, &t)
                .await
                .map(|_| "Rapport transmis.".to_string())
        });
    };
    view! {
        <li class="dis-rapport">
            <p>
                <strong>"Incident "{r.numero.clone()}</strong>
                " — à rendre pour le "{r.echeance.format("%d/%m/%Y").to_string()}
            </p>
            <RetourEcriture ecriture=ecriture/>
            <ZoneTexte id=format!("dis-rapport-{id}") libelle="Votre rapport".to_string() valeur=texte
                aide="Les faits tels que vous les avez vus, sans jugement.".to_string()/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>"Transmettre le rapport"</Bouton>
        </li>
    }
}

// ═══════════════════════════════════ File de traitement ═══════════════════════════════════

/// DIS-281 : la liste à ressaisir dans Charlemagne pendant l'année de doublon.
#[component]
fn Report() -> impl IntoView {
    let auj = crate::noyau::temps::aujourdhui();
    let du = RwSignal::new(
        auj.checked_sub_days(chrono::Days::new(7))
            .unwrap_or(auj)
            .to_string(),
    );
    let au = RwSignal::new(auj.to_string());
    view! {
        <details>
            <summary>"À reporter dans Charlemagne"</summary>
            <p>"Punitions, sanctions et effacements de la période, sans les textes."</p>
            <ent_web_ui::ChampTexte id="dis-report-du" libelle="Du" valeur=du genre="date"/>
            <ent_web_ui::ChampTexte id="dis-report-au" libelle="Au" valeur=au genre="date"/>
            <a class="ui-btn ui-btn--secondaire" download="a-reporter.csv"
                href=move || format!("/web/api/discipline/report-saisie/csv?du={}&au={}", du.get(), au.get())>"Télécharger"</a>
        </details>
    }
}

#[component]
pub fn PageFileDiscipline() -> impl IntoView {
    let moteur = use_droits_moteur();
    let filtre = RwSignal::new(FiltreFile::ATraiter.code().to_string());
    let file = LocalResource::new(|| async { session::client().discipline_file().await });
    view! {
        <Title text="Discipline : file de traitement"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Incidents à traiter".to_string()
            sous_titre="Les plus graves d'abord, puis les plus anciens. Un incident se clôt quand chaque élève concerné a sa suite.".to_string()
        >
            <LienBouton href="/web/discipline/declarer" variante=Variante::Secondaire>"Déclarer un incident"</LienBouton>
            {move || moteur.get().a_etablissement("discipline.parametrer").then(|| view! { <LienBouton href=navigation::CATALOGUE_DISCIPLINE variante=Variante::Secondaire>"Punitions et faits"</LienBouton> })}
        </EnTetePage>
        {move || moteur.get().a_etablissement("sanctions.prononcer").then(|| view! { <Report/> })}
        {move || match file.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la file…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! { <FileChargee lignes=l filtre=filtre/> }.into_any(),
        }}
    }
}

#[component]
fn FileChargee(lignes: Vec<LigneFileDto>, filtre: RwSignal<String>) -> impl IntoView {
    let (a_prendre, sans_suite, graves) = compteurs(&lignes);
    let ton_a_prendre = if a_prendre > 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    };
    let ton_sans_suite = if sans_suite > 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    };
    let ton_graves = if graves > 0 {
        TonEtat::Mal
    } else {
        TonEtat::Ok
    };
    let lignes = StoredValue::new(lignes);
    let options: Vec<(String, String)> = FiltreFile::TOUS
        .iter()
        .map(|f| (f.code().to_string(), f.libelle().to_string()))
        .collect();
    view! {
        <div class="dis-stats">
            <Statistique libelle="À prendre en charge" valeur=a_prendre.to_string()
                ton=ton_a_prendre/>
            <Statistique libelle="Élèves sans suite décidée" valeur=sans_suite.to_string()
                ton=ton_sans_suite/>
            <Statistique libelle="Graves en cours" valeur=graves.to_string()
                ton=ton_graves/>
        </div>
        <GroupeChoix nom="dis-filtre".to_string() legende="Afficher".to_string() valeur=filtre options=options/>
        {move || {
            let f = FiltreFile::depuis_code(&filtre.get());
            let v = lignes.with_value(|l| file_affichee(l, f));
            if v.is_empty() {
                return view! {
                    <EtatVide titre="Rien à afficher" message="Aucun incident ne correspond à ce filtre."/>
                }.into_any();
            }
            let tronque = v.len() > LIGNES_MAX;
            let total = v.len();
            view! {
                <p class="texte-attenue" role="status">{format!("{total} incident(s).")}</p>
                <TableFile lignes=v.into_iter().take(LIGNES_MAX).collect()/>
                {tronque.then(|| view! {
                    <p class="texte-attenue">{format!("Les {LIGNES_MAX} premiers sont affichés ; affinez le filtre.")}</p>
                })}
            }.into_any()
        }}
    }
}

#[component]
fn TableFile(lignes: Vec<LigneFileDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Incidents : numéro, date, lieu, gravité, état, élèves sans suite"</caption>
            <thead>
                <tr>
                    <th scope="col">"Incident"</th>
                    <th scope="col">"Survenu le"</th>
                    <th scope="col">"Lieu"</th>
                    <th scope="col">"Gravité"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"À décider"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|l| {
                    let ouvert = est_ouvert(&l.etat);
                    let attente = if !ouvert {
                        String::new()
                    } else {
                        let mut p = Vec::new();
                        if l.eleves_sans_suite > 0 {
                            p.push(format!("{} élève(s) sans suite", l.eleves_sans_suite));
                        }
                        if l.rapports_attendus > 0 {
                            p.push(format!("{} rapport(s) attendu(s)", l.rapports_attendus));
                        }
                        p.join(" · ")
                    };
                    view! {
                        <tr>
                            <th scope="row"><a href=lien_fiche(l.id)>{l.numero.clone()}</a></th>
                            <td>{date_heure_paris(l.survenu_le)}</td>
                            <td>{libelle_lieu(&l.lieu_type)}</td>
                            <td><Badge libelle=libelle_gravite(&l.gravite).to_string() ton=ton(&l.gravite)/></td>
                            <td>
                                <Badge libelle=libelle_etat(&l.etat).to_string() ton=ton_etat(&l.etat)/>
                                {l.engagement_obligatoire.then(|| view! {
                                    " "<Badge libelle="Procédure obligatoire".to_string() ton=TonEtat::Mal/>
                                })}
                                {l.fait_constate.then(|| view! {
                                    " "<Badge libelle="Fait constaté".to_string() ton=TonEtat::Info/>
                                })}
                            </td>
                            <td>{attente}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}
