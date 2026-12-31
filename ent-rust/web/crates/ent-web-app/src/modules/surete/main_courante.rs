//! **Main courante de l'accueil** (`/web/main-courante`, socle 14, AC6) : inscrire un fait, lire le jour, corriger ;
//! direction et vie scolaire donnent suite et relisent ; la direction règle. Le serveur décide de tout.

use ent_types::accueil::{McEntreeDto, McReglageDto};
use ent_types::accueil::{McQualificationDto, QUALIFICATIONS_MC};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleve::ChoixEleve;
use super::modele::{corps_fait, libelle, CATEGORIES_MC, DESTINATAIRES_MC, PERSONNES_MC};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[derive(Clone, Copy)]
struct Formulaire {
    correction: RwSignal<Option<Uuid>>,
    categorie: RwSignal<String>,
    heure: RwSignal<String>,
    texte: RwSignal<String>,
    personnes: [(&'static str, &'static str, RwSignal<bool>); 8],
    transmis: RwSignal<String>,
}

impl Formulaire {
    fn nouveau() -> Self {
        Self {
            correction: RwSignal::new(None),
            categorie: RwSignal::new("autre".to_string()),
            heure: RwSignal::new(String::new()),
            texte: RwSignal::new(String::new()),
            personnes: PERSONNES_MC.map(|(c, l)| (c, l, RwSignal::new(false))),
            transmis: RwSignal::new(String::new()),
        }
    }

    fn vider(self) {
        let _ = self.correction.try_set(None);
        let _ = self.categorie.try_set("autre".to_string());
        let _ = self.heure.try_set(String::new());
        let _ = self.texte.try_set(String::new());
        let _ = self.transmis.try_set(String::new());
        for (_, _, s) in self.personnes {
            let _ = s.try_set(false);
        }
    }

    fn reprendre(self, e: &McEntreeDto) {
        self.correction.set(Some(e.id));
        self.categorie.set(e.categorie.clone());
        self.heure.set(String::new());
        self.texte.set(e.texte.clone().unwrap_or_default());
        self.transmis.set(e.transmis_a.clone().unwrap_or_default());
        for (c, _, s) in self.personnes {
            s.set(e.personnes.iter().any(|p| p == c));
        }
    }
}

#[component]
pub fn PageMainCourante() -> impl IntoView {
    let moteur = use_droits_moteur();
    let suivre = Memo::new(move |_| moteur.get().a("accueil.main_courante.suivre"));
    let regler = Memo::new(move |_| moteur.get().a("accueil.registre"));
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let form = Formulaire::nouveau();
    let jour = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().main_courante_jour().await }
    });
    let categories = Memo::new(move |_| match jour.get() {
        Some(Ok(j)) => j.categories,
        _ => Vec::new(),
    });
    view! {
        <Title text="Main courante"/>
        <EnTetePage
            surtitre="Accueil".to_string()
            titre="Main courante".to_string()
            sous_titre="Les faits de la journée à l'accueil, dans l'ordre. Rien ne s'efface : on corrige par une nouvelle ligne.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || {
            let c = categories.get();
            (!c.is_empty()).then(|| view! { <Saisie form=form categories=c ecriture=ecriture/> })
        }}
        <section aria-labelledby="mc-jour">
            <h2 id="mc-jour" class="vs-section-titre">"Aujourd'hui"</h2>
            {move || match jour.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la main courante…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| jour.refetch())/> }.into_any(),
                Some(Ok(j)) if j.entrees.is_empty() => view! { <EtatVide titre="Rien à signaler" message="Aucun fait inscrit aujourd'hui."/> }.into_any(),
                Some(Ok(j)) => view! {
                    <ul class="dis-personnes">
                        {j.entrees.into_iter().map(|e| view! { <Entree e=e form=Some(form)/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || suivre.get().then(|| view! { <ASuivre version=version ecriture=ecriture/> })}
        {move || suivre.get().then(|| view! { <Historique/> })}
        {move || regler.get().then(|| view! { <Reglages version=version ecriture=ecriture/> })}
    }
}

#[component]
fn Saisie(form: Formulaire, categories: Vec<String>, ecriture: Ecriture) -> impl IntoView {
    let enregistrer = move |_| {
        let personnes: Vec<&str> = form
            .personnes
            .iter()
            .filter(|(_, _, s)| s.get_untracked())
            .map(|(c, _, _)| *c)
            .collect();
        let corps = corps_fait(
            &form.categorie.get_untracked(),
            aujourdhui(),
            &form.heure.get_untracked(),
            &form.texte.get_untracked(),
            &personnes,
            &form.transmis.get_untracked(),
        );
        let correction = form.correction.get_untracked();
        match corps {
            Ok(b) => ecriture.lancer_unique(
                "La réponse n'est pas arrivée : vérifiez la liste avant de recommencer.",
                async move {
                    match correction {
                        Some(id) => session::client().corriger_main_courante(id, &b).await?,
                        None => session::client().noter_main_courante(&b).await?,
                    };
                    form.vider();
                    Ok("Fait inscrit.".to_string())
                },
            ),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let options: Vec<(String, String)> = categories
        .iter()
        .map(|c| (c.clone(), libelle(&CATEGORIES_MC, c)))
        .collect();
    let destinataires: Vec<(String, String)> = DESTINATAIRES_MC
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <section aria-labelledby="mc-saisie">
            <h2 id="mc-saisie" class="vs-section-titre">
                {move || if form.correction.get().is_some() { "Corriger un fait" } else { "Inscrire un fait" }}
            </h2>
            <Alerte niveau=Niveau::Info titre="Des faits, sans donnée de santé : désignez les personnes par leur rôle."/>
            <div class="dis-ligne">
                <Selection id="mc-categorie" libelle="Catégorie" valeur=form.categorie options=options/>
                <ChampTexte id="mc-heure" libelle="Heure du fait (vide : maintenant ou inchangée)" valeur=form.heure genre="time"/>
                <Selection id="mc-transmis" libelle="À suivre par" valeur=form.transmis options=destinataires/>
            </div>
            <ZoneTexte id="mc-texte" libelle="Ce qui s'est passé (500 caractères)" valeur=form.texte requis=true/>
            <fieldset class="dis-ligne">
                <legend>"Personnes concernées"</legend>
                {form.personnes.into_iter().map(|(c, l, s)| view! {
                    <Case id=format!("mc-p-{c}") libelle=l coche=s/>
                }).collect_view()}
            </fieldset>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                {move || form.correction.get().is_some().then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| form.vider())>"Annuler la correction"</Bouton>
                })}
            </div>
        </section>
    }
}

fn moment(d: chrono::DateTime<chrono::Utc>) -> String {
    d.with_timezone(&chrono::Local)
        .format("%d/%m à %H:%M")
        .to_string()
}

#[component]
fn Entree(e: McEntreeDto, form: Option<Formulaire>) -> impl IntoView {
    let efface = "(texte effacé)".to_string();
    let personnes = e
        .personnes
        .iter()
        .map(|p| libelle(&PERSONNES_MC, p))
        .collect::<Vec<_>>()
        .join(", ");
    let entete = format!(
        "{} · {}",
        moment(e.survenu_le),
        libelle(&CATEGORIES_MC, &e.categorie)
    );
    let detail = format!(
        "{}{}",
        if personnes.is_empty() {
            String::new()
        } else {
            format!("Concernés : {personnes}. ")
        },
        e.transmis_a
            .as_deref()
            .map(|d| format!("À suivre par : {}.", libelle(&DESTINATAIRES_MC, d)))
            .unwrap_or_default()
    );
    let reference = e.id;
    let texte = e.texte.clone().unwrap_or_else(|| efface.clone());
    let id = e.id;
    let qualif = e.qualification.as_ref().map(|q| {
        let base = libelle(&QUALIFICATIONS_MC, &q.qualification);
        q.gravite
            .map_or(base.clone(), |g| format!("{base} (gravité {g})"))
    });
    let versions = e.versions.clone();
    let suites = e.suites.clone();
    let corriger = form.filter(|_| e.corrigeable).map(|f| {
        let e = e.clone();
        view! {
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| f.reprendre(&e))>"Corriger"</Bouton>
            </div>
        }
    });
    view! {
        <li class="dis-personne">
            <p><strong>{entete}</strong></p>
            <p>{texte}</p>
            <p class="texte-attenue">{detail}</p>
            <crate::modules::suivi_protection::LienPreoccupation origine="main_courante" reference=reference discret=true/>
            {versions.into_iter().map(|v| view! {
                <p class="texte-attenue">{format!(
                    "Remplacé (saisi le {}) : {}",
                    moment(v.saisi_le),
                    v.texte.unwrap_or_else(|| "(texte effacé)".to_string())
                )}</p>
            }).collect_view()}
            {suites.into_iter().map(|s| view! {
                <p>{format!("Suite du {} : {}", moment(s.saisi_le), s.texte.unwrap_or_else(|| efface.clone()))}</p>
            }).collect_view()}
            {qualif.map(|q| view! { <p><strong>{format!("Qualification : {q}")}</strong></p> })}
            {corriger}
            <Qualifier id=id/>
            <Designer id=id/>
        </li>
    }
}

/// Dire quel élève le fait concerne : la direction et le CPE le retrouvent sur sa fiche.
#[component]
fn Designer(id: Uuid) -> impl IntoView {
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let ouvert = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let designer = move |_| {
        let Some((eleve, nom)) = choisi.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .designer_eleve_main_courante(id, eleve)
                .await?;
            choisi.try_set(None);
            Ok(format!("{nom} désigné dans ce fait."))
        });
    };
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|v| *v = !*v))>"Élève concerné"</Bouton>
        <Show when=move || ouvert.get()>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="mc-eleve" choisi=choisi/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(designer)>"Désigner cet élève"</Bouton>
        </Show>
    }
}

/// Qualification et récapitulatif « Faits établissement », réservés à la direction.
#[component]
fn Qualifier(id: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let direction = Memo::new(move |_| moteur.get().a("accueil.securite.valider"));
    let choix = RwSignal::new("trace".to_string());
    let gravite = RwSignal::new("1".to_string());
    let recap = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let enregistrer = move |_| {
        let q = choix.get_untracked();
        let b = McQualificationDto {
            gravite: (q == "faits_etablissement")
                .then(|| gravite.get_untracked().parse().unwrap_or(1)),
            qualification: q,
        };
        ecriture.lancer(async move {
            session::client().qualifier_main_courante(id, &b).await?;
            Ok("Qualification enregistrée. Rechargez la page pour la voir.".to_string())
        });
    };
    let preparer = move |_| {
        ecriture.lancer(async move {
            let r = session::client().recapitulatif_faits(id).await?;
            recap.try_set(Some(r.texte));
            Ok("Récapitulatif prêt à recopier.".to_string())
        });
    };
    view! {
        <Show when=move || direction.get()>
            <details>
                <summary>"Qualifier ce fait"</summary>
                <RetourEcriture ecriture=ecriture/>
                <Selection id=format!("mc-q-{id}") libelle="Qualification" valeur=choix
                    options={QUALIFICATIONS_MC.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Show when=move || choix.get() == "faits_etablissement">
                    <Selection id=format!("mc-g-{id}") libelle="Gravité" valeur=gravite
                        options={vec![("1".to_string(), "1".to_string()), ("2".to_string(), "2".to_string()), ("3".to_string(), "3".to_string())]}/>
                </Show>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(preparer)>"Préparer pour Faits établissement"</Bouton>
                </div>
                {move || recap.get().map(|t| view! { <pre class="dis-texte">{t}</pre> })}
            </details>
        </Show>
    }
}

#[component]
fn ASuivre(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().main_courante_a_suivre().await }
    });
    view! {
        <section aria-labelledby="mc-suivre">
            <h2 id="mc-suivre" class="vs-section-titre">"À suivre"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des faits à suivre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout est suivi" message="Aucun fait transmis en attente."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|e| view! { <Suite e=e ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Suite(e: McEntreeDto, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let texte = RwSignal::new(String::new());
    let envoyer = move |_| {
        let t = texte.get_untracked();
        if t.trim().is_empty() {
            ecriture
                .erreur
                .set(Some("Écrivez la suite donnée.".to_string()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .suivre_main_courante(id, &t)
                .await
                .map(|_| "Suite enregistrée.".to_string())
        })
    };
    view! {
        <Entree e=e form=None/>
        <li class="dis-personne">
            <ZoneTexte id=format!("mc-suite-{id}") libelle="Suite donnée" valeur=texte/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(envoyer)>"Enregistrer la suite"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Historique() -> impl IntoView {
    let (du, au) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    Effect::new(move |_| {
        let j = aujourdhui();
        au.set(j.to_string());
        du.set((j - chrono::Duration::days(7)).to_string());
    });
    let demande = RwSignal::new(None::<(String, String)>);
    let liste = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                Some((du, au)) => Some(session::client().main_courante_historique(&du, &au).await),
                None => None,
            }
        }
    });
    let afficher = move |_| demande.set(Some((du.get_untracked(), au.get_untracked())));
    view! {
        <section aria-labelledby="mc-historique">
            <h2 id="mc-historique" class="vs-section-titre">"Relire (31 jours au plus, lecture enregistrée)"</h2>
            <div class="dis-ligne">
                <ChampTexte id="mc-du" libelle="Du" valeur=du genre="date"/>
                <ChampTexte id="mc-au" libelle="au" valeur=au genre="date"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(afficher)>"Afficher"</Bouton>
                <a class="ui-btn ui-btn--secondaire" download="main-courante.csv"
                    href=move || format!("/web/api/accueil/main-courante/csv?du={}&au={}", du.get(), au.get())>"Télécharger (direction)"</a>
            </div>
            {move || match liste.get().flatten() {
                None => None,
                Some(Err(e)) => Some(view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any()),
                Some(Ok(l)) if l.is_empty() => Some(view! { <EtatVide titre="Aucun fait" message="Rien sur cette période."/> }.into_any()),
                Some(Ok(l)) => Some(view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|e| view! { <Entree e=e form=None/> }).collect_view()}
                    </ul>
                }.into_any()),
            }}
        </section>
    }
}

#[component]
fn Reglages(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let reglage = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().main_courante_reglage().await }
    });
    view! {
        <section aria-labelledby="mc-reglages">
            <h2 id="mc-reglages" class="vs-section-titre">"Réglages"</h2>
            {move || match reglage.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormulaireReglage r=r ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireReglage(r: McReglageDto, ecriture: Ecriture) -> impl IntoView {
    let conservation = RwSignal::new(r.conservation_mois.to_string());
    let retro = RwSignal::new(r.retro_heures.to_string());
    let proposees = CATEGORIES_MC.map(|(c, l)| {
        (
            c,
            l,
            RwSignal::new(!r.categories_masquees.iter().any(|m| m == c)),
        )
    });
    let enregistrer = move |_| {
        let (Ok(m), Ok(h)) = (
            conservation.get_untracked().trim().parse::<i16>(),
            retro.get_untracked().trim().parse::<i16>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Durées : des nombres entiers.".to_string()));
            return;
        };
        let b = McReglageDto {
            conservation_mois: m,
            retro_heures: h,
            categories_masquees: proposees
                .iter()
                .filter(|(_, _, s)| !s.get_untracked())
                .map(|(c, _, _)| c.to_string())
                .collect(),
        };
        ecriture.lancer(async move {
            session::client()
                .regler_main_courante(&b)
                .await
                .map(|_| "Réglages enregistrés.".to_string())
        })
    };
    view! {
        <div class="dis-ligne">
            <ChampTexte id="mc-conservation" libelle="Conservation (mois, 1 à 60)" valeur=conservation genre="number"/>
            <ChampTexte id="mc-retro" libelle="Saisie après coup (heures, 1 à 168)" valeur=retro genre="number"/>
        </div>
        <fieldset class="dis-ligne">
            <legend>"Catégories proposées"</legend>
            {proposees.into_iter().filter(|(c, _, _)| *c != "autre").map(|(c, l, s)| view! {
                <Case id=format!("mc-cat-{c}") libelle=l coche=s/>
            }).collect_view()}
        </fieldset>
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer les réglages"</Bouton>
        </div>
    }
}
