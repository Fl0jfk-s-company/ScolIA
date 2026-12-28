//! Cours de l'emploi du temps (`/web/edt/cours`, droit `edt.gerer`) : créer, modifier et supprimer un cours (jour,
//! heures, classe ou groupe, matière, professeur, salle, semaine A/B) et importer un fichier CSV. Routes
//! `/edt/admin/creneaux` et `/edt/import` : le serveur décide des droits et des conflits (409 avec leur liste).

mod heures;
mod modele;

use ent_types::edt_s2::{ConflitEdtDto, CreneauAdminDto};
use ent_types::structure_groupes::GroupeDto;
use ent_web_api::{conflits_de, ApiError, ClasseApi};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    composer, horaire, libelle_jour, libelle_semaine_ab, phrase_conflit, Saisie, JOURS, SEMAINES,
};

/// Listes de choix du formulaire. Matières, salles et groupes sont facultatifs : sans eux, saisie libre.
#[derive(Clone)]
struct Choix {
    classes: Vec<ClasseApi>,
    profs: Vec<(String, String)>,
    matieres: Vec<String>,
    salles: Vec<String>,
    groupes: Vec<GroupeDto>,
}

async fn charger_choix() -> Result<Choix, ApiError> {
    let client = session::client();
    let classes = client.classes(aujourdhui()).await?;
    let profs = client
        .annuaire_personnel("", "actif")
        .await?
        .into_iter()
        .filter_map(|a| a.user_id.map(|u| (u.to_string(), a.nom_affiche)))
        .collect();
    let matieres = client
        .matieres_structure(false)
        .await
        .map(|l| l.into_iter().map(|m| m.libelle).collect())
        .unwrap_or_default();
    let salles = client
        .salles()
        .await
        .map(|l| l.into_iter().map(|s| s.code).collect())
        .unwrap_or_default();
    let groupes = client
        .groupes_structure(None, "", false)
        .await
        .unwrap_or_default();
    Ok(Choix {
        classes,
        profs,
        matieres,
        salles,
        groupes,
    })
}

/// Champs du formulaire.
#[derive(Clone, Copy)]
struct Champs {
    classe: RwSignal<String>,
    groupe: RwSignal<String>,
    matiere: RwSignal<String>,
    prof: RwSignal<String>,
    jour: RwSignal<String>,
    debut: RwSignal<String>,
    fin: RwSignal<String>,
    salle: RwSignal<String>,
    semaine: RwSignal<String>,
}

impl Champs {
    fn nouveau() -> Self {
        let champ = || RwSignal::new(String::new());
        Self {
            classe: champ(),
            groupe: champ(),
            matiere: champ(),
            prof: champ(),
            jour: champ(),
            debut: champ(),
            fin: champ(),
            salle: champ(),
            semaine: champ(),
        }
    }

    fn saisie(&self) -> Saisie {
        Saisie {
            classe: self.classe.get_untracked(),
            groupe: self.groupe.get_untracked(),
            matiere: self.matiere.get_untracked(),
            prof: self.prof.get_untracked(),
            jour: self.jour.get_untracked(),
            debut: self.debut.get_untracked(),
            fin: self.fin.get_untracked(),
            salle: self.salle.get_untracked(),
            semaine: self.semaine.get_untracked(),
        }
    }

    fn remplir(&self, c: &CreneauAdminDto) {
        self.classe.set(c.classe.trim().to_string());
        self.groupe
            .set(c.groupe_id.map(|g| g.to_string()).unwrap_or_default());
        self.matiere.set(c.matiere_libelle.clone());
        self.prof.set(c.prof_user_id.to_string());
        self.jour.set(c.jour_semaine.to_string());
        self.debut.set(c.heure_debut.format("%H:%M").to_string());
        self.fin.set(c.heure_fin.format("%H:%M").to_string());
        self.salle.set(c.salle.clone().unwrap_or_default());
        self.semaine.set(c.semaine_ab.clone());
    }

    fn vider(&self) {
        for s in [
            self.classe,
            self.groupe,
            self.matiere,
            self.prof,
            self.jour,
            self.debut,
            self.fin,
            self.salle,
            self.semaine,
        ] {
            s.set(String::new());
        }
    }
}

/// Options d'une liste : entrée vide, valeurs, et la valeur du cours modifié si elle n'est plus proposée.
fn options_avec(
    vide: &str,
    valeurs: Vec<(String, String)>,
    actuelle: Option<(String, String)>,
) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), vide.to_string())];
    o.extend(valeurs);
    if let Some((v, l)) = actuelle {
        if !v.is_empty() && !o.iter().any(|(x, _)| *x == v) {
            o.push((v, l));
        }
    }
    o
}

#[component]
pub fn PageCoursEdt() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Cours de l'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Cours".to_string()
            sous_titre="Créer, modifier et supprimer les cours de la semaine type.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cet écran est réservé au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/><heures::HeuresAnnee/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let peut_ecrire = Signal::derive(move || moteur.get().peut_gerer_edt());
    let filtre = RwSignal::new(String::new());
    let choix = LocalResource::new(charger_choix);
    let creneaux = LocalResource::new(move || {
        let classe = filtre.get();
        async move {
            let classe = (!classe.is_empty()).then_some(classe);
            session::client()
                .creneaux_admin(classe.as_deref(), None, None)
                .await
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| creneaux.refetch()));
    let champs = Champs::nouveau();
    let edition = RwSignal::new(None::<CreneauAdminDto>);
    let conflits = RwSignal::new(Vec::<ConflitEdtDto>::new());
    let erreur = RwSignal::new(None::<String>);
    let a_supprimer = RwSignal::new(None::<Uuid>);
    let confirmer = RwSignal::new(false);
    let titre = NodeRef::<leptos::html::H2>::new();

    let annuler_edition = move || {
        edition.set(None);
        champs.vider();
        conflits.set(Vec::new());
        erreur.set(None);
    };
    let modifier = Callback::new(move |c: CreneauAdminDto| {
        champs.remplir(&c);
        edition.set(Some(c));
        conflits.set(Vec::new());
        erreur.set(None);
        if let Some(h) = titre.get_untracked() {
            let _ = h.focus();
        }
    });
    let demander_suppression = Callback::new(move |id: Uuid| {
        a_supprimer.set(Some(id));
        confirmer.set(true);
    });
    let supprimer = Callback::new(move |_| {
        let Some(id) = a_supprimer.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            match session::client().supprimer_creneau(id).await {
                Err(ApiError::Conflit(_)) => Err(ApiError::Conflit(
                    "des séances ou des appels sont déjà rattachés à ce cours : modifiez-le ou annulez ses séances".into(),
                )),
                Err(e) => Err(e),
                Ok(()) => {
                    if edition.get_untracked().is_some_and(|c| c.id == id) {
                        edition.set(None);
                        champs.vider();
                    }
                    Ok("Cours supprimé.".to_string())
                }
            }
        });
    });
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        conflits.set(Vec::new());
        let courant = edition.get_untracked();
        let site = courant.as_ref().map(|c| c.site.clone()).unwrap_or_default();
        let saisie = match composer(&champs.saisie(), &site) {
            Ok(s) => s,
            Err(m) => return erreur.set(Some(m)),
        };
        let id = courant.map(|c| c.id);
        ecriture.lancer(async move {
            let client = session::client();
            let resultat = match id {
                Some(id) => client.modifier_creneau(id, &saisie, false).await,
                None => client.creer_creneau(&saisie, false).await,
            };
            match resultat {
                Ok(_) => {
                    edition.set(None);
                    champs.vider();
                    Ok(if id.is_some() {
                        "Cours modifié.".to_string()
                    } else {
                        "Cours créé.".to_string()
                    })
                }
                Err(e) => match conflits_de(&e) {
                    Some(r) => {
                        conflits.set(r.conflits);
                        Err(ApiError::Conflit(
                            "cours en conflit (voir la liste ci-dessous), rien n'a été enregistré"
                                .into(),
                        ))
                    }
                    None => Err(e),
                },
            }
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || (!conflits.get().is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Erreur titre="Conflits d'emploi du temps".to_string()>
                <ul>{conflits.get().iter().map(|c| view! { <li>{phrase_conflit(c)}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        <Show when=move || peut_ecrire.get()>
            <section class="pile carte" aria-labelledby="cours-formulaire">
                <h2 id="cours-formulaire" tabindex="-1" node_ref=titre class="vs-section-titre">
                    {move || if edition.get().is_some() { "Modifier le cours" } else { "Nouveau cours" }}
                </h2>
                {move || match choix.get() {
                    None => view! { <Squelette lignes=4 libelle="Chargement des listes…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/> }.into_any(),
                    Some(Ok(c)) => view! { <ChampsCours choix=c champs=champs edition=edition/> }.into_any(),
                }}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <form on:submit=enregistrer novalidate>
                    <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                        "Enregistrer le cours"
                    </Bouton>
                    {move || edition.get().is_some().then(|| view! {
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| annuler_edition())>
                            "Annuler la modification"
                        </Bouton>
                    })}
                </form>
            </section>
        </Show>
        <section class="pile" aria-labelledby="cours-liste">
            <h2 id="cours-liste">"Cours en place"</h2>
            {move || choix.get().and_then(Result::ok).map(|c| {
                let options = options_avec(
                    "Toutes les classes",
                    c.classes.iter().map(|k| (k.code.clone(), k.code.clone())).collect(),
                    None,
                );
                view! { <Selection id="cours-filtre" libelle="Classe affichée" valeur=filtre options=options/> }
            })}
            {move || match creneaux.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement des cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| creneaux.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun cours" message="Aucun cours n'est enregistré pour ce choix."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <TableCours cours=l peut_ecrire=peut_ecrire modifier=modifier supprimer=demander_suppression/>
                }.into_any(),
            }}
        </section>
        <Show when=move || peut_ecrire.get()>
            <ImportCsv ecriture=ecriture/>
        </Show>
        <Confirmation ouvert=confirmer id="cours-supprimer" titre="Supprimer ce cours ?"
            message="Le cours disparaît de l'emploi du temps. La suppression est refusée s'il a déjà des séances ou des appels."
            libelle_confirmer="Supprimer" danger=true on_confirmer=supprimer/>
    }
}

#[component]
fn ChampsCours(
    choix: Choix,
    champs: Champs,
    edition: RwSignal<Option<CreneauAdminDto>>,
) -> impl IntoView {
    let classes: Vec<(String, String)> = choix
        .classes
        .iter()
        .map(|c| (c.code.trim().to_string(), c.code.clone()))
        .collect();
    let choix = StoredValue::new(choix);
    let jours: Vec<(String, String)> = JOURS
        .iter()
        .map(|(j, l)| (j.to_string(), l.to_string()))
        .collect();
    let semaines: Vec<(String, String)> = SEMAINES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <div class="ra-formulaire">
            <Selection id="cours-classe" libelle="Classe" valeur=champs.classe
                options=options_avec("Choisir la classe…", classes, None) requis=true/>
            {move || {
                let classe = champs.classe.get();
                let actuel = edition
                    .get()
                    .and_then(|c| c.groupe_id.map(|g| (g.to_string(), c.groupe.unwrap_or_else(|| "Groupe actuel".into()))));
                let options = choix.with_value(|x| {
                    let id = x.classes.iter().find(|k| k.code.trim() == classe).map(|k| k.id);
                    let groupes: Vec<(String, String)> = x
                        .groupes
                        .iter()
                        .filter(|g| id.is_some_and(|id| g.classes.is_empty() || g.classes.contains(&id)))
                        .map(|g| (g.id.to_string(), format!("{} — {}", g.code, g.libelle)))
                        .collect();
                    options_avec("Classe entière", groupes, actuel)
                });
                view! { <Selection id="cours-groupe" libelle="Groupe" valeur=champs.groupe options=options/> }
            }}
            {move || {
                let actuel = edition.get().map(|c| (c.matiere_libelle.clone(), c.matiere_libelle));
                let matieres = choix.with_value(|x| x.matieres.clone());
                if matieres.is_empty() {
                    view! { <ChampTexte id="cours-matiere" libelle="Matière" valeur=champs.matiere requis=true/> }.into_any()
                } else {
                    let l = matieres.into_iter().map(|m| (m.clone(), m)).collect();
                    view! {
                        <Selection id="cours-matiere" libelle="Matière" valeur=champs.matiere
                            options=options_avec("Choisir la matière…", l, actuel) requis=true/>
                    }.into_any()
                }
            }}
            {move || {
                let actuel = edition.get().map(|c| {
                    (c.prof_user_id.to_string(), c.prof_nom.unwrap_or_else(|| "Professeur actuel".into()))
                });
                let profs = choix.with_value(|x| x.profs.clone());
                view! {
                    <Selection id="cours-prof" libelle="Professeur" valeur=champs.prof
                        options=options_avec("Choisir le professeur…", profs, actuel) requis=true/>
                }
            }}
            <Selection id="cours-jour" libelle="Jour" valeur=champs.jour
                options=options_avec("Choisir le jour…", jours, None) requis=true/>
            <ChampTexte id="cours-debut" libelle="Début" valeur=champs.debut genre="time" requis=true/>
            <ChampTexte id="cours-fin" libelle="Fin" valeur=champs.fin genre="time" requis=true/>
            {move || {
                let actuel = edition.get().and_then(|c| c.salle.map(|s| (s.clone(), s)));
                let salles = choix.with_value(|x| x.salles.clone());
                if salles.is_empty() {
                    view! { <ChampTexte id="cours-salle" libelle="Salle (facultatif)" valeur=champs.salle/> }.into_any()
                } else {
                    let l = salles.into_iter().map(|s| (s.clone(), s)).collect();
                    view! {
                        <Selection id="cours-salle" libelle="Salle" valeur=champs.salle
                            options=options_avec("Sans salle", l, actuel)/>
                    }.into_any()
                }
            }}
            <Selection id="cours-semaine" libelle="Semaine" valeur=champs.semaine options=semaines/>
        </div>
    }
}

#[component]
fn TableCours(
    cours: Vec<CreneauAdminDto>,
    peut_ecrire: Signal<bool>,
    modifier: Callback<CreneauAdminDto>,
    supprimer: Callback<Uuid>,
) -> impl IntoView {
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Cours de l'emploi du temps"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Jour"</th>
                        <th scope="col">"Horaire"</th>
                        <th scope="col">"Classe ou groupe"</th>
                        <th scope="col">"Matière"</th>
                        <th scope="col">"Professeur"</th>
                        <th scope="col">"Salle"</th>
                        <th scope="col">"Semaine"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {cours.into_iter().map(|c| {
                        let id = c.id;
                        let heures = horaire(c.heure_debut, c.heure_fin);
                        let public = match &c.groupe {
                            Some(g) => format!("{} · {g}", c.classe),
                            None => c.classe.clone(),
                        };
                        let nom = format!("{} {} {heures}", c.matiere_libelle, libelle_jour(c.jour_semaine));
                        let (l1, l2) = (format!("Modifier le cours {nom}"), format!("Supprimer le cours {nom}"));
                        let copie = StoredValue::new(c.clone());
                        view! {
                            <tr>
                                <th scope="row">{libelle_jour(c.jour_semaine)}</th>
                                <td>{heures}</td>
                                <td>{public}</td>
                                <td>{c.matiere_libelle.clone()}</td>
                                <td>{c.prof_nom.clone().unwrap_or_default()}</td>
                                <td>{c.salle.clone().unwrap_or_default()}</td>
                                <td>{libelle_semaine_ab(&c.semaine_ab)}</td>
                                <td>
                                    {move || peut_ecrire.get().then(|| {
                                        let (l1, l2) = (l1.clone(), l2.clone());
                                        view! {
                                            <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=l1
                                                on_click=Callback::new(move |_| modifier.run(copie.get_value()))>"Modifier"</Bouton>
                                            <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=l2
                                                on_click=Callback::new(move |_| supprimer.run(id))>"Supprimer"</Bouton>
                                        }
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

/// Import CSV : vérification d'abord, puis application du même contenu.
#[component]
fn ImportCsv(ecriture: Ecriture) -> impl IntoView {
    let csv = RwSignal::new(String::new());
    // Contenu vérifié sans conflit : lui seul peut être importé.
    let verifie = RwSignal::new(None::<String>);
    let rapport = RwSignal::new(None::<String>);
    let lancer = move |apercu: bool| {
        let contenu = csv.get_untracked();
        if contenu.trim().is_empty() {
            return rapport.set(Some("Collez d'abord les lignes à importer.".into()));
        }
        rapport.set(None);
        ecriture.lancer(async move {
            let r = session::client()
                .importer_edt_csv(&contenu, apercu, "pronote")
                .await?;
            rapport.set(Some(format!(
                "{} : {} ligne(s) lue(s), {} retenue(s), {} conflit(s).",
                if apercu { "Vérification" } else { "Import" },
                r.lines,
                r.ok_count,
                r.conflicts
            )));
            if apercu {
                verifie.set((r.conflicts == 0).then_some(contenu));
                Ok("Vérification terminée.".to_string())
            } else {
                csv.set(String::new());
                verifie.set(None);
                Ok("Cours importés.".to_string())
            }
        });
    };
    view! {
        <details class="pile">
            <summary>"Importer des cours (CSV)"</summary>
            <p class="texte-attenue">
                "Une ligne par cours : Classe;Matière;E-mail du professeur;Jour;Début;Fin;Salle;Semaine. Exemple : 4B;Français;a.martin@exemple.fr;Lundi;08h00;09h00;B12;A. L'import ajoute des cours, il n'en remplace aucun."
            </p>
            <ZoneTexte id="cours-csv" libelle="Lignes à importer" valeur=csv/>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| lancer(true))>"Vérifier"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    desactive=Signal::derive(move || verifie.get() != Some(csv.get()))
                    on_click=Callback::new(move |_| lancer(false))>"Importer"</Bouton>
            </div>
            {move || rapport.get().map(|r| view! { <Alerte niveau=Niveau::Info titre=r/> })}
        </details>
    }
}
