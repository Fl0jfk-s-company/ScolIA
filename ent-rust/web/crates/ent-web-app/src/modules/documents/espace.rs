//! Un espace : fil d'Ariane, dossiers et fichiers, envoi, partage, versions, membres, corbeille.

use ent_web_api::{
    ApercuCorbeilleDossier, Collegue, Contenu, DossierVue, ElementVue, ReponseDepot,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use uuid::Uuid;

use super::casier::Remettre;
use super::cours::{a_un_cours, CoursPanneau};
use super::echanges::Commentaires;
use super::fichiers::lire_fichiers;
use super::modele::{convertible, libelle_droit, libelle_role, taille_lisible};
use super::ADRESSE;
use crate::modules::cahier::fichiers::ouvrir_adresse;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};

/// Fichier en attente d'envoi : nom, type, octets.
type EnAttente = (String, String, Vec<u8>);

/// Ce sur quoi porte le dialogue ouvert.
#[derive(Clone, PartialEq)]
struct Cible {
    /// `dossiers` ou `elements`.
    genre: &'static str,
    id: Uuid,
    nom: String,
}

async fn telecharger(element: Uuid, version: Option<i32>) -> Result<(), String> {
    let lien = session::client()
        .espaces_telechargement(element, version)
        .await
        .map_err(message_echec)?;
    ouvrir_adresse(&session::client().adresse_signee(&lien.url))
}

#[component]
pub(super) fn BoutonTelecharger(element: Uuid, nom: String) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    view! {
        <button type="button" class="documents__lien" on:click=move |_| spawn_local(async move {
            erreur.set(telecharger(element, None).await.err());
        })>{nom}</button>
        {move || erreur.get().map(|m| view! { <span role="alert" class="documents__note">{m}</span> })}
    }
}

/// Choix d'un collègue par recherche ; `choisi` reçoit la personne retenue.
#[component]
pub(super) fn ChoixCollegue(id: &'static str, choisi: RwSignal<Option<Collegue>>) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<Collegue>::new());
    let message = RwSignal::new(None::<String>);
    let chercher = move |_| {
        let q = recherche.get_untracked().trim().to_string();
        if q.chars().count() < 2 {
            message.set(Some("Saisissez au moins deux lettres du nom.".into()));
            return;
        }
        spawn_local(async move {
            match session::client().espaces_collegues(&q).await {
                Ok(l) => {
                    message.set(l.is_empty().then(|| "Aucun collègue trouvé.".to_string()));
                    resultats.set(l);
                }
                Err(e) => message.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <div class="documents__recherche">
            <ChampTexte id=id libelle="Nom du collègue" valeur=recherche genre="search"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Chercher"</Bouton>
        </div>
        <p role="status">{move || message.get()}</p>
        {move || choisi.get().map(|c| view! { <p>"Choisi : "<strong>{c.nom_affiche}</strong></p> })}
        <ul class="documents__lignes">
            {move || resultats.get().into_iter().map(|c| {
                let c2 = c.clone();
                view! {
                    <li>
                        <button type="button" class="documents__lien" on:click=move |_| { choisi.set(Some(c2.clone())); resultats.set(Vec::new()); }>
                            {c.nom_affiche.clone()}
                        </button>
                        {c.fonction.clone().map(|f| view! { <span class="documents__note">{f}</span> })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
pub fn PageEspace() -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    let espace = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|s| s.parse::<Uuid>().ok())
    });
    let dossier = Memo::new(move |_| {
        query
            .with(|q| q.get("dossier"))
            .and_then(|s| s.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Documents"/>
        {move || match espace.get() {
            None => view! { <EtatVide titre="Espace introuvable" message="Revenez à la liste des documents."/> }.into_any(),
            Some(id) => view! { <Espace id=id dossier=dossier/> }.into_any(),
        }}
    }
}

#[component]
fn Espace(id: Uuid, dossier: Memo<Option<Uuid>>) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().espace_detail(id).await });
    // « Voir comme un élève » (animateur d'un espace avec élèves) : même page, contenu filtré par le serveur.
    let comme_eleve = RwSignal::new(false);
    let contenu = LocalResource::new(move || {
        let d = dossier.get();
        let vue = comme_eleve.get();
        async move { session::client().espace_contenu(id, d, vue).await }
    });
    let propose_vue_eleve = Memo::new(move |_| {
        detail.get().and_then(Result::ok).is_some_and(|d| {
            d.espace.role == "animateur"
                && matches!(
                    d.espace.type_espace.as_str(),
                    "cours" | "groupe" | "classe" | "delegues" | "instance" | "projet"
                )
        })
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        contenu.refetch();
        detail.refetch();
    }));
    let aller = use_navigate();

    // Envoi : une file, un fichier à la fois ; un nom déjà pris attend le choix de la personne.
    let file = StoredValue::new(Vec::<EnAttente>::new());
    let conflit = RwSignal::new(None::<String>);
    let conflit_ouvert = RwSignal::new(false);
    let envoi = RwSignal::new(None::<String>);
    let envoyer_file = move |choix_premier: Option<&'static str>| {
        if envoi.get_untracked().is_some() {
            return;
        }
        let dossier = dossier.get_untracked();
        ecriture.erreur.set(None);
        envoi.set(Some("Envoi en cours…".into()));
        spawn_local(async move {
            let mut choix = choix_premier;
            let mut faits = 0usize;
            while let Some((nom, mime, octets)) = file.with_value(|f| f.first().cloned()) {
                envoi.set(Some(format!("Envoi de « {nom} »…")));
                let client = session::client();
                let demande = client
                    .espaces_demander_depot(id, dossier, &nom, octets.len(), &mime, choix.take())
                    .await;
                let resultat = match demande {
                    Ok(ReponseDepot::Autorise(d)) => {
                        client.espaces_envoyer(&d, &octets).await.map(|_| ())
                    }
                    Ok(ReponseDepot::NomDejaPris { .. }) => {
                        conflit.set(Some(nom));
                        conflit_ouvert.set(true);
                        envoi.set(None);
                        return;
                    }
                    Err(e) => Err(e),
                };
                file.update_value(|f| {
                    f.remove(0);
                });
                match resultat {
                    Ok(()) => faits += 1,
                    Err(e) => {
                        ecriture
                            .erreur
                            .set(Some(format!("« {nom} » : {}", message_echec(e))));
                    }
                }
            }
            envoi.set(None);
            if faits > 0 {
                ecriture.annonce.set(format!("{faits} fichier(s) envoyé(s). L'antivirus les vérifie avant qu'ils soient visibles des autres."));
                contenu.refetch();
                detail.refetch();
            }
        });
    };
    let choisir_fichiers = move |ev: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&ev);
        spawn_local(async move {
            let mut refus = Vec::new();
            for f in lire_fichiers(&input).await {
                match f {
                    Ok(x) => file.update_value(|l| l.push(x)),
                    Err(m) => refus.push(m),
                }
            }
            input.set_value("");
            if !refus.is_empty() {
                ecriture.erreur.set(Some(refus.join(" ")));
            }
            envoyer_file(None);
        });
    };

    // Dialogues.
    let nom_saisi = RwSignal::new(String::new());
    let nouveau_dossier = RwSignal::new(false);
    let renommer = RwSignal::new(None::<Cible>);
    let renommer_ouvert = RwSignal::new(false);
    let deplacer = RwSignal::new(None::<Cible>);
    let deplacer_ouvert = RwSignal::new(false);
    let destination = RwSignal::new(String::new());
    let partager = RwSignal::new(None::<Cible>);
    let partager_ouvert = RwSignal::new(false);
    let versions = RwSignal::new(None::<Cible>);
    let versions_ouvert = RwSignal::new(false);
    let jeter = RwSignal::new(None::<(Cible, Option<ApercuCorbeilleDossier>)>);
    let jeter_ouvert = RwSignal::new(false);
    let membres_ouvert = RwSignal::new(false);
    let remettre = RwSignal::new(None::<Cible>);
    let remise_ouverte = RwSignal::new(false);
    let commente = RwSignal::new(None::<(Cible, bool)>);
    let commentaires_ouverts = RwSignal::new(false);
    let regler = RwSignal::new(None::<Cible>);
    let regle_ouverte = RwSignal::new(false);
    let regle_choisie = RwSignal::new("aucune".to_string());
    let corbeille_ouvert = RwSignal::new(false);
    let note_nature = RwSignal::new(None::<&'static str>);
    let note_nouvelle = RwSignal::new(false);
    let note_url = RwSignal::new(String::new());
    let note_texte = RwSignal::new(String::new());
    let note = RwSignal::new(None::<Cible>);
    let note_ouverte = RwSignal::new(false);
    let ouvrir_nouvelle = move |nature: &'static str| {
        nom_saisi.set(String::new());
        note_url.set(String::new());
        note_texte.set(String::new());
        note_nature.set(Some(nature));
        note_nouvelle.set(true);
    };
    let creer_note = Callback::new(move |_| {
        let nom = nom_saisi.get_untracked().trim().to_string();
        let Some(nature) = note_nature.get_untracked().filter(|_| !nom.is_empty()) else {
            return;
        };
        let url = note_url.get_untracked();
        let texte = note_texte.get_untracked();
        note_nouvelle.set(false);
        let parent = dossier.get_untracked();
        ecriture.lancer(async move {
            let (url, texte) = if nature == "lien" {
                (Some(url), None)
            } else {
                (None, Some(texte))
            };
            session::client()
                .espaces_note_creer(id, parent, nature, &nom, url.as_deref(), texte.as_deref())
                .await?;
            Ok(if nature == "lien" {
                "Lien ajouté.".to_string()
            } else {
                "Page ajoutée.".to_string()
            })
        });
    });

    let creer_dossier = Callback::new(move |_| {
        let nom = nom_saisi.get_untracked().trim().to_string();
        if nom.is_empty() {
            return;
        }
        nouveau_dossier.set(false);
        let parent = dossier.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .espace_creer_dossier(id, parent, &nom)
                .await?;
            Ok("Dossier créé.".to_string())
        });
    });
    let valider_renommage = Callback::new(move |_| {
        let nom = nom_saisi.get_untracked().trim().to_string();
        let Some(c) = renommer.get_untracked().filter(|_| !nom.is_empty()) else {
            return;
        };
        renommer_ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .espaces_renommer(c.genre, c.id, &nom)
                .await?;
            Ok("Renommé.".to_string())
        });
    });
    let valider_deplacement = Callback::new(move |_| {
        let Some(c) = deplacer.get_untracked() else {
            return;
        };
        let vers = destination.get_untracked().parse::<Uuid>().ok();
        deplacer_ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .espaces_deplacer(c.genre, c.id, vers)
                .await?;
            Ok("Déplacé.".to_string())
        });
    });
    let confirmer_corbeille = Callback::new(move |_| {
        let Some((c, _)) = jeter.get_untracked() else {
            return;
        };
        jeter_ouvert.set(false);
        ecriture.lancer(async move {
            if c.genre == "dossiers" {
                session::client().espaces_jeter_dossier(c.id, true).await?;
            } else {
                session::client().espaces_jeter_fichier(c.id).await?;
            }
            Ok("Mis à la corbeille.".to_string())
        });
    });
    // Aperçu d'abord : rien n'est déplacé avant la confirmation.
    let demander_corbeille = Callback::new(move |c: Cible| {
        if c.genre == "elements" {
            jeter.set(Some((c, None)));
            jeter_ouvert.set(true);
            return;
        }
        spawn_local(async move {
            match session::client().espaces_jeter_dossier(c.id, false).await {
                Ok(a) => {
                    jeter.set(Some((c, Some(a))));
                    jeter_ouvert.set(true);
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    });
    let actions = Actions {
        renommer: Callback::new(move |c: Cible| {
            nom_saisi.set(c.nom.clone());
            renommer.set(Some(c));
            renommer_ouvert.set(true);
        }),
        deplacer: Callback::new(move |c: Cible| {
            destination.set(String::new());
            deplacer.set(Some(c));
            deplacer_ouvert.set(true);
        }),
        partager: Callback::new(move |c: Cible| {
            partager.set(Some(c));
            partager_ouvert.set(true);
        }),
        versions: Callback::new(move |c: Cible| {
            versions.set(Some(c));
            versions_ouvert.set(true);
        }),
        jeter: demander_corbeille,
        regle: None,
        commenter: Callback::new(move |c: (Cible, bool)| {
            commente.set(Some(c));
            commentaires_ouverts.set(true);
        }),
        remettre: None,
        convertir: None,
        ouvrir_note: Callback::new(move |c: Cible| {
            note.set(Some(c));
            note_ouverte.set(true);
        }),
    };
    let bureautique =
        LocalResource::new(|| async { session::client().bureautique_reglage().await });
    let convertir = Callback::new(move |c: Cible| {
        ecriture.lancer(async move {
            let r = session::client().bureautique_convertir(c.id).await?;
            Ok(r.message)
        });
    });
    let ouvrir_remise = Callback::new(move |c: Cible| {
        remettre.set(Some(c));
        remise_ouverte.set(true);
    });
    let ouvrir_regle = Callback::new(move |c: Cible| {
        regle_choisie.set("aucune".to_string());
        regler.set(Some(c));
        regle_ouverte.set(true);
    });
    let valider_regle = Callback::new(move |_| {
        let Some(c) = regler.get_untracked() else {
            return;
        };
        let regle = regle_choisie.get_untracked();
        regle_ouverte.set(false);
        ecriture.lancer(async move {
            session::client().espace_dossier_regle(c.id, &regle).await?;
            Ok("Accès au dossier mis à jour.".to_string())
        });
    });

    let role = Memo::new(move |_| detail.get().and_then(Result::ok).map(|d| d.espace.role));
    let libelle_espace = Signal::derive(move || {
        detail
            .get()
            .and_then(Result::ok)
            .map(|d| d.espace.libelle)
            .unwrap_or_else(|| "Documents".to_string())
    });
    let lu = move || contenu.get().and_then(Result::ok);
    let peut_ecrire = Memo::new(move |_| lu().is_some_and(|c| c.peut_ecrire));
    let destinations = Signal::derive(move || destinations(lu(), deplacer.get()));

    view! {
        {move || view! {
            <EnTetePage
                surtitre="Documents".to_string()
                titre=libelle_espace.get()
                sous_titre=role.get().map(|r| format!("Votre rôle : {}", libelle_role(&r))).unwrap_or_else(|| "Partagé avec vous.".to_string())
            />
        }}
        <RetourEcriture ecriture=ecriture/>
        <p role="status">{move || envoi.get()}</p>
        <nav class="documents__fil" aria-label="Chemin">
            <A href=ADRESSE>"Documents"</A>
            " / "
            <A href=move || format!("{ADRESSE}/{id}")>{move || libelle_espace.get()}</A>
            {move || lu().map(|c| c.chemin.into_iter().map(|d| view! {
                " / "
                <A href=format!("{ADRESSE}/{id}?dossier={}", d.id)>{d.nom}</A>
            }).collect_view())}
        </nav>
        <div class="documents__outils">
            <Show when=move || peut_ecrire.get()>
                <label class="ui-btn ui-btn--primaire documents__envoyer">
                    "Envoyer des fichiers"
                    <input type="file" multiple=true class="ui-sr" on:change=choisir_fichiers/>
                </label>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { nom_saisi.set(String::new()); nouveau_dossier.set(true); })>
                    "Nouveau dossier"
                </Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir_nouvelle("lien"))>"Ajouter un lien"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvrir_nouvelle("page"))>"Nouvelle page"</Bouton>
            </Show>
            <Show when=move || propose_vue_eleve.get()>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| comme_eleve.update(|v| *v = !*v))>
                    {move || if comme_eleve.get() { "Revenir à ma vue" } else { "Voir comme un élève" }}
                </Bouton>
            </Show>
            <Show when=move || role.get().is_some() && !comme_eleve.get()>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| membres_ouvert.set(true))>"Membres"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| corbeille_ouvert.set(true))>"Corbeille"</Bouton>
            </Show>
        </div>
        <Show when=move || comme_eleve.get()>
            <p role="status">"Vous voyez ce qu'un élève voit ici : les règles des dossiers sont appliquées et rien n'est modifiable."</p>
        </Show>
        {move || match contenu.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contenu.refetch())/> }.into_any(),
            Some(Ok(c)) if c.dossiers.is_empty() && c.elements.is_empty() => view! {
                <EtatVide titre="Dossier vide" message="Envoyez un fichier ou créez un dossier."/>
            }.into_any(),
            Some(Ok(c)) => {
                let anime_partage = detail
                    .get()
                    .and_then(Result::ok)
                    .is_some_and(|d| d.espace.role == "animateur" && d.espace.type_espace != "personnel");
                let anime = detail
                    .get()
                    .and_then(Result::ok)
                    .is_some_and(|d| d.espace.role == "animateur");
                let active = bureautique.get().and_then(Result::ok).is_some_and(|r| r.conversion == "simulee");
                let (anime_partage, anime, active) = if comme_eleve.get_untracked() {
                    (false, false, false)
                } else {
                    (anime_partage, anime, active)
                };
                let actions = Actions {
                    regle: anime_partage.then_some(ouvrir_regle),
                    convertir: active.then_some(convertir),
                    remettre: anime.then_some(ouvrir_remise),
                    ..actions
                };
                view! { <Listing contenu=c espace=id actions=actions vue_eleve=comme_eleve.get_untracked()/> }.into_any()
            }
        }}

        <Dialogue ouvert=nouveau_dossier titre="Nouveau dossier" id="doc-nouveau-dossier">
            <ChampTexte id="doc-dossier-nom" libelle="Nom du dossier" valeur=nom_saisi requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| nouveau_dossier.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=creer_dossier>"Créer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=note_nouvelle titre="Ajouter" id="doc-note-nouvelle">
            <ChampTexte id="doc-note-nom" libelle="Titre" valeur=nom_saisi requis=true/>
            {move || match note_nature.get() {
                Some("lien") => view! { <ChampTexte id="doc-note-url" libelle="Adresse (https://…)" valeur=note_url genre="url" requis=true/> }.into_any(),
                _ => view! { <ZoneTexte id="doc-note-texte" libelle="Texte" valeur=note_texte requis=true/> }.into_any(),
            }}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| note_nouvelle.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=creer_note>"Ajouter"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=note_ouverte titre="Lien ou page" id="doc-note">
            {move || note.get().map(|c| view! { <Note element=c.id apres=Callback::new(move |_| { note_ouverte.set(false); contenu.refetch(); })/> })}
        </Dialogue>
        <Dialogue ouvert=renommer_ouvert titre="Renommer" id="doc-renommer">
            <ChampTexte id="doc-nouveau-nom" libelle="Nouveau nom" valeur=nom_saisi requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| renommer_ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=valider_renommage>"Renommer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=deplacer_ouvert titre="Déplacer" id="doc-deplacer">
            <p>{move || deplacer.get().map(|c| format!("« {} » vers :", c.nom))}</p>
            {move || view! { <Selection id="doc-destination" libelle="Destination" valeur=destination options=destinations.get()/> }}
            <p class="documents__note">"Pour aller plus loin dans l'arborescence, ouvrez d'abord le dossier voulu puis déplacez depuis son parent."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| deplacer_ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=valider_deplacement>"Déplacer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=jeter_ouvert titre="Mettre à la corbeille ?" id="doc-jeter">
            {move || jeter.get().map(|(c, apercu)| view! {
                <p>"« "{c.nom}" » ira à la corbeille. Vous pourrez le restaurer."</p>
                {apercu.map(|a| view! {
                    <p>{format!("{} dossier(s) et {} fichier(s) sont concernés.", a.nb_dossiers, a.nb_elements)}</p>
                    {(!a.elements_d_autrui.is_empty()).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre=format!("Des fichiers déposés par d'autres : {}", a.elements_d_autrui.join(", "))/>
                    })}
                })}
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| jeter_ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Danger on_click=confirmer_corbeille>"Mettre à la corbeille"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=conflit_ouvert titre="Ce nom existe déjà" id="doc-conflit">
            <p>{move || conflit.get().map(|n| format!("Un fichier « {n} » est déjà là. Rien n'est écrasé : choisissez."))}</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                    conflit_ouvert.set(false);
                    file.update_value(|f| { if !f.is_empty() { f.remove(0); } });
                    envoyer_file(None);
                })>"Ignorer ce fichier"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { conflit_ouvert.set(false); envoyer_file(Some("nouveau_fichier")); })>"Garder les deux"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| { conflit_ouvert.set(false); envoyer_file(Some("nouvelle_version")); })>"Nouvelle version"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=partager_ouvert titre="Partager" id="doc-partager">
            {move || partager.get().filter(|_| partager_ouvert.get()).map(|c| view! { <Partage cible=c/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| partager_ouvert.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=versions_ouvert titre="Versions" id="doc-versions">
            {move || versions.get().filter(|_| versions_ouvert.get()).map(|c| view! { <Versions cible=c apres=Callback::new(move |_| contenu.refetch())/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| versions_ouvert.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=commentaires_ouverts titre="Commentaires" id="doc-commentaires">
            {move || commente.get().filter(|_| commentaires_ouverts.get()).map(|(c, masque)| view! {
                <Commentaires element=c.id espace=id nom=c.nom masque=masque apres=Callback::new(move |_| {
                    commentaires_ouverts.set(false);
                    contenu.refetch();
                })/>
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| commentaires_ouverts.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=remise_ouverte titre="Remettre aux élèves" id="doc-remettre">
            {move || remettre.get().filter(|_| remise_ouverte.get()).map(|c| view! {
                <Remettre element=c.id nom=c.nom fait=Callback::new(move |_| remise_ouverte.set(false))/>
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| remise_ouverte.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=regle_ouverte titre="Accès au dossier" id="doc-regle">
            <p>{move || regler.get().map(|c| format!("« {} » : qui peut faire quoi ? Ce réglage restreint les droits, il n'en ajoute jamais.", c.nom))}</p>
            <Selection id="doc-regle-choix" libelle="Accès" valeur=regle_choisie options=vec![
                ("aucune".to_string(), "Comme le reste de l'espace".to_string()),
                ("lecture_seule_eleves".to_string(), "Les élèves lisent seulement".to_string()),
                ("depot_sans_lecture".to_string(), "Boîte de dépôt : on dépose sans voir les autres".to_string()),
                ("animateurs_seuls".to_string(), "Réservé aux animateurs".to_string()),
            ]/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| regle_ouverte.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=valider_regle>"Appliquer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=membres_ouvert titre="Membres" id="doc-membres">
            {move || {
                let d = detail.get().and_then(Result::ok);
                let aller = aller.clone();
                d.filter(|_| membres_ouvert.get()).map(|d| if a_un_cours(&d.espace.type_espace) {
                    view! { <CoursPanneau detail=d apres=Callback::new(move |_| { detail.refetch(); contenu.refetch(); })/> }.into_any()
                } else {
                    view! {
                        <Membres detail=d apres=Callback::new(move |_| detail.refetch())
                            quitte=Callback::new(move |_| aller(ADRESSE, Default::default()))/>
                    }.into_any()
                })
            }}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| membres_ouvert.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=corbeille_ouvert titre="Corbeille" id="doc-corbeille">
            {move || corbeille_ouvert.get().then(|| view! {
                <Corbeille espace=id animateur=role.get().as_deref() == Some("animateur") apres=Callback::new(move |_| { contenu.refetch(); detail.refetch(); })/>
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| corbeille_ouvert.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Destinations possibles : la racine, les dossiers du chemin et les sous-dossiers affichés (jamais soi-même).
fn destinations(contenu: Option<Contenu>, cible: Option<Cible>) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Racine de l'espace".to_string())];
    let Some(c) = contenu else { return v };
    let soi = cible.filter(|x| x.genre == "dossiers").map(|x| x.id);
    v.extend(
        c.chemin
            .iter()
            .chain(c.dossiers.iter())
            .filter(|d| Some(d.id) != soi && Some(d.id) != c.dossier_id)
            .map(|d| (d.id.to_string(), d.nom.clone())),
    );
    v
}

#[derive(Clone, Copy)]
struct Actions {
    renommer: Callback<Cible>,
    deplacer: Callback<Cible>,
    partager: Callback<Cible>,
    versions: Callback<Cible>,
    jeter: Callback<Cible>,
    /// Règle d'accès d'un dossier ; `None` hors des espaces partagés que j'anime.
    regle: Option<Callback<Cible>>,
    /// Remise au casier ; `None` si je n'anime pas cet espace.
    remettre: Option<Callback<Cible>>,
    /// Commentaires d'un fichier ; le booléen dit s'il est masqué.
    commenter: Callback<(Cible, bool)>,
    /// Aperçu converti ; `None` tant que l'établissement n'a pas activé la conversion.
    convertir: Option<Callback<Cible>>,
    /// Ouvre un lien ou une page.
    ouvrir_note: Callback<Cible>,
}

#[component]
fn Listing(contenu: Contenu, espace: Uuid, actions: Actions, vue_eleve: bool) -> impl IntoView {
    let ecrire = contenu.peut_ecrire;
    // Un élève ne partage pas : en « vue élève », aucun bouton de partage.
    let membre = contenu.role.is_some() && !vue_eleve;
    view! {
        <ul class="documents__lignes">
            {contenu.dossiers.into_iter().map(|d| view! { <LigneDossier d=d espace=espace ecrire=ecrire membre=membre actions=actions/> }).collect_view()}
            {contenu.elements.into_iter().map(|e| view! { <LigneFichier e=e ecrire=ecrire membre=membre actions=actions/> }).collect_view()}
        </ul>
    }
}

#[component]
fn BoutonsCommuns(cible: Cible, ecrire: bool, membre: bool, actions: Actions) -> impl IntoView {
    let droits = use_droits();
    let c = StoredValue::new(cible);
    view! {
        // Un partage se fait entre personnels : un élève n'a pas le bouton.
        {(membre && droits.get_untracked().personnel).then(|| view! {
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| actions.partager.run(c.get_value()))>"Partager"</Bouton>
        })}
        {ecrire.then(|| view! {
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| actions.renommer.run(c.get_value()))>"Renommer"</Bouton>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| actions.deplacer.run(c.get_value()))>"Déplacer"</Bouton>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| actions.jeter.run(c.get_value()))>"Corbeille"</Bouton>
        })}
    }
}

#[component]
fn LigneDossier(
    d: DossierVue,
    espace: Uuid,
    ecrire: bool,
    membre: bool,
    actions: Actions,
) -> impl IntoView {
    let cible = Cible {
        genre: "dossiers",
        id: d.id,
        nom: d.nom.clone(),
    };
    view! {
        <li>
            <A href=format!("{ADRESSE}/{espace}?dossier={}", d.id)><strong>{d.nom.clone()}"/"</strong></A>
            <span class="documents__note">{format!("{} élément(s)", d.nb_elements)}</span>
            <span class="documents__actions">
                {actions.regle.map(|regle| {
                    let c = StoredValue::new(cible.clone());
                    view! { <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| regle.run(c.get_value()))>"Accès"</Bouton> }
                })}
                <BoutonsCommuns cible=cible ecrire=ecrire membre=membre actions=actions/>
            </span>
        </li>
    }
}

#[component]
fn LigneFichier(e: ElementVue, ecrire: bool, membre: bool, actions: Actions) -> impl IntoView {
    let cible = Cible {
        genre: "elements",
        id: e.id,
        nom: e.nom.clone(),
    };
    let c2 = cible.clone();
    let c3 = cible.clone();
    let c4 = cible.clone();
    let en_analyse = e.etat == "analyse";
    let disponible = e.etat == "disponible";
    let masque = e.etat == "masque";
    let c5 = StoredValue::new(cible.clone());
    let fichier = e.nature != "lien" && e.nature != "page";
    let pastille = match e.nature.as_str() {
        "lien" => Some("Lien"),
        "page" => Some("Page"),
        _ => None,
    };
    let c6 = StoredValue::new(cible.clone());
    view! {
        <li>
            {if !fichier {
                view! {
                    <button type="button" class="documents__lien" on:click=move |_| actions.ouvrir_note.run(c6.get_value())>{e.nom.clone()}</button>
                    {pastille.map(|l| view! { <Badge libelle=l.to_string() ton=TonEtat::Neutre/> })}
                }.into_any()
            } else if en_analyse {
                view! { <span>{e.nom.clone()}</span> <Badge libelle="Vérification antivirus".to_string() ton=TonEtat::Avertissement/> }.into_any()
            } else {
                view! { <BoutonTelecharger element=e.id nom=e.nom.clone()/> }.into_any()
            }}
            {masque.then(|| view! { <Badge libelle="Masqué".to_string() ton=TonEtat::Neutre/> })}
            <span class="documents__note">
                {e.taille.map(taille_lisible)}" · "{e.auteur_nom.clone()}" · "{date_heure_paris(e.modifie_le)}
                {e.version_numero.filter(|v| *v > 1).map(|v| format!(" · version {v}"))}
            </span>
            <span class="documents__actions">
                {fichier.then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| actions.versions.run(c2.clone()))>"Versions"</Bouton>
                })}
                {(disponible || masque).then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| actions.commenter.run((c5.get_value(), masque)))>"Commentaires"</Bouton>
                })}
                {actions.convertir.filter(|_| fichier && disponible && convertible(&c4.nom)).map(|f| {
                    let c = StoredValue::new(c4.clone());
                    view! { <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| f.run(c.get_value()))>"Aperçu converti"</Bouton> }
                })}
                {actions.remettre.filter(|_| fichier && disponible).map(|f| {
                    let c = StoredValue::new(c3);
                    view! { <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| f.run(c.get_value()))>"Remettre aux élèves"</Bouton> }
                })}
                <BoutonsCommuns cible=cible ecrire=ecrire membre=membre actions=actions/>
            </span>
        </li>
    }
}

#[component]
fn Note(element: Uuid, apres: Callback<()>) -> impl IntoView {
    let lue =
        LocalResource::new(
            move || async move { session::client().espaces_note_lire(element).await },
        );
    let saisie = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| apres.run(())));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match lue.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lue.refetch())/> }.into_any(),
            Some(Ok(n)) => {
                let lien = n.nature == "lien";
                let valeur = if lien { n.url.clone() } else { n.texte.clone() }.unwrap_or_default();
                saisie.set(valeur.clone());
                let enregistrer = move |_| {
                    let v = saisie.get_untracked();
                    ecriture.lancer(async move {
                        let (url, texte) = if lien { (Some(v), None) } else { (None, Some(v)) };
                        session::client().espaces_note_modifier(element, url.as_deref(), texte.as_deref()).await?;
                        Ok("Enregistré.".to_string())
                    });
                };
                view! {
                    <h3>{n.nom.clone()}</h3>
                    {if lien {
                        view! { <p><a href=valeur.clone() target="_blank" rel="external noopener noreferrer">{format!("{valeur} (nouvel onglet)")}</a></p> }.into_any()
                    } else {
                        view! { <p class="documents__page">{valeur.clone()}</p> }.into_any()
                    }}
                    {n.peut_modifier.then(|| view! {
                        {if lien {
                            view! { <ChampTexte id="doc-note-adresse" libelle="Adresse" valeur=saisie genre="url"/> }.into_any()
                        } else {
                            view! { <ZoneTexte id="doc-note-corps" libelle="Texte" valeur=saisie/> }.into_any()
                        }}
                        <Bouton variante=Variante::Primaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Partage(cible: Cible) -> impl IntoView {
    let (genre, id) = (cible.genre, cible.id);
    let partages = LocalResource::new(move || async move {
        session::client().espaces_partages_de(genre, id).await
    });
    let choisi = RwSignal::new(None::<Collegue>);
    let droit = RwSignal::new("lecture".to_string());
    let fin = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| partages.refetch()));
    let ajouter = move |_| {
        let Some(c) = choisi.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Cherchez puis choisissez un collègue.".into()));
            return;
        };
        let droit = droit.get_untracked();
        let fin = fin.get_untracked().parse().ok();
        ecriture.lancer(async move {
            session::client()
                .espaces_partager(genre, id, c.personne_id, &droit, fin)
                .await?;
            choisi.set(None);
            Ok(format!("Partagé avec {}.", c.nom_affiche))
        });
    };
    view! {
        <p>"« "{cible.nom.clone()}" »"</p>
        <RetourEcriture ecriture=ecriture/>
        <ChoixCollegue id="doc-partage-collegue" choisi=choisi/>
        <Selection id="doc-droit" libelle="Droit" valeur=droit options=vec![
            ("lecture".to_string(), libelle_droit("lecture").to_string()),
            ("ecriture".to_string(), libelle_droit("ecriture").to_string()),
        ]/>
        <ChampTexte id="doc-fin" libelle="Jusqu'au (facultatif)" valeur=fin genre="date"/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Partager"</Bouton>
        <h3>"Déjà partagé avec"</h3>
        {move || match partages.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| partages.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Personne pour l'instant."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="documents__lignes">
                    {l.into_iter().map(|p| {
                        let pid = p.id;
                        view! {
                            <li>
                                {p.destinataire_nom.clone()}
                                <span class="documents__note">{libelle_droit(&p.droit)}{p.fin.map(|f| format!(" · jusqu'au {}", date_complete(f)))}</span>
                                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().espaces_retirer_partage(pid).await?;
                                    Ok("Partage retiré.".to_string())
                                }))>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Versions(cible: Cible, apres: Callback<()>) -> impl IntoView {
    let id = cible.id;
    let versions =
        LocalResource::new(move || async move { session::client().espaces_versions(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        versions.refetch();
        apres.run(());
    }));
    view! {
        <p>"« "{cible.nom.clone()}" »"</p>
        <RetourEcriture ecriture=ecriture/>
        {move || match versions.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versions.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="documents__lignes">
                    {l.into_iter().map(|v| {
                        let n = v.numero;
                        view! {
                            <li>
                                <strong>{format!("Version {n}")}</strong>
                                {v.courante.then(|| view! { <Badge libelle="Actuelle".to_string() ton=TonEtat::Ok/> })}
                                <span class="documents__note">{v.auteur_nom.clone()}" · "{date_heure_paris(v.cree_le)}" · "{taille_lisible(v.taille)}</span>
                                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| spawn_local(async move {
                                    if let Err(e) = telecharger(id, Some(n)).await {
                                        ecriture.erreur.set(Some(e));
                                    }
                                }))>"Télécharger"</Bouton>
                                {(!v.courante).then(|| view! {
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().espaces_restaurer_version(id, n).await?;
                                        Ok(format!("Version {n} restaurée."))
                                    }))>"Restaurer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Membres(
    detail: ent_web_api::EspaceDetail,
    apres: Callback<()>,
    quitte: Callback<()>,
) -> impl IntoView {
    let id = detail.espace.id;
    let animateur = detail.espace.role == "animateur";
    let personnel = detail.espace.type_espace == "personnel";
    let choisi = RwSignal::new(None::<Collegue>);
    let role = RwSignal::new("contributeur".to_string());
    let ecriture = Ecriture::nouveau(apres);
    let ajouter = move |_| {
        let Some(c) = choisi.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Cherchez puis choisissez un collègue.".into()));
            return;
        };
        let role = role.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .espaces_ajouter_membre(id, c.personne_id, &role)
                .await?;
            choisi.set(None);
            Ok(format!("{} a été invité(e).", c.nom_affiche))
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        {personnel.then(|| view! { <p>"Votre espace personnel n'a pas de membres : partagez plutôt un fichier ou un dossier."</p> })}
        <ul class="documents__lignes">
            {detail.membres.into_iter().map(|m| {
                let pid = m.personne_id;
                view! {
                    <li>
                        {m.nom_affiche.clone()}
                        <span class="documents__note">{libelle_role(&m.role)}</span>
                        {(animateur && !personnel).then(|| view! {
                            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().espaces_retirer_membre(id, pid).await?;
                                Ok("Membre retiré.".to_string())
                            }))>"Retirer"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {(animateur && !personnel).then(|| view! {
            <ChoixCollegue id="doc-membre-collegue" choisi=choisi/>
            <Selection id="doc-role" libelle="Rôle" valeur=role options=vec![
                ("lecteur".to_string(), "Lecteur".to_string()),
                ("contributeur".to_string(), "Contributeur".to_string()),
                ("animateur".to_string(), "Animateur".to_string()),
            ]/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Inviter"</Bouton>
        })}
        {(!personnel).then(|| view! {
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| spawn_local(async move {
                match session::client().espaces_quitter(id).await {
                    Ok(()) => quitte.run(()),
                    Err(e) => ecriture.erreur.set(Some(message_echec(e))),
                }
            }))>"Quitter l'espace"</Bouton>
        })}
    }
}

#[component]
fn Corbeille(espace: Uuid, animateur: bool, apres: Callback<()>) -> impl IntoView {
    let lignes =
        LocalResource::new(
            move || async move { session::client().espaces_corbeille(espace).await },
        );
    let confirme = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        lignes.refetch();
        apres.run(());
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match lignes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"La corbeille est vide."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="documents__lignes">
                    {l.into_iter().map(|x| {
                        let (genre, xid) = (x.genre.clone(), x.id);
                        view! {
                            <li>
                                {x.nom.clone()}
                                <span class="documents__note">
                                    "Supprimé le "{date_heure_paris(x.supprime_le)}" par "{x.auteur_nom.clone()}
                                    ", effacé le "{date_heure_paris(x.purge_le)}
                                    {x.figee.then_some(" · conservé par ailleurs")}
                                </span>
                                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                                    let genre = genre.clone();
                                    ecriture.lancer(async move {
                                        session::client().espaces_restaurer(&genre, xid).await?;
                                        Ok("Restauré.".to_string())
                                    })
                                })>"Restaurer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {animateur.then(|| view! {
                    <Show when=move || confirme.get() fallback=move || view! {
                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirme.set(true))>"Vider la corbeille"</Bouton>
                    }>
                        <p>"Vider efface définitivement ces éléments."</p>
                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| {
                            confirme.set(false);
                            ecriture.lancer(async move {
                                session::client().espaces_vider_corbeille(espace).await?;
                                Ok("Corbeille vidée.".to_string())
                            });
                        })>"Confirmer l'effacement définitif"</Bouton>
                    </Show>
                })}
            }.into_any(),
        }}
    }
}
