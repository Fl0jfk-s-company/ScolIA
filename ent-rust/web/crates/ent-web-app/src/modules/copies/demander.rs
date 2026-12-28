//! Demander des copies : déposer le fichier (pages lues aussitôt), choisir ses classes, les finitions et le jour ;
//! le volume et le circuit sont annoncés avant l'envoi.

use ent_types::demandes::{
    FichierCopiesDto, FichierCopiesEnvoiDto, FinitionsCopiesDto, OptionsCopiesDto,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Taille, Variante, ZoneTexte,
};
use leptos::html::Input;
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{annoncer, Saisie};
use crate::modules::cahier::fichiers::{lire_fichier_choisi, Lecture};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

/// Une classe ou un groupe du formulaire.
#[derive(Clone, Copy)]
struct Ligne {
    classe: Option<Uuid>,
    groupe: Option<Uuid>,
    coche: RwSignal<bool>,
    nombre: RwSignal<String>,
}

#[component]
pub fn Demander(options: OptionsCopiesDto, ecriture: Ecriture) -> impl IntoView {
    let fichiers = RwSignal::new(Vec::<FichierCopiesDto>::new());
    let erreur = RwSignal::new(None::<String>);
    let envoi_fichier = RwSignal::new(false);
    let champ: NodeRef<Input> = NodeRef::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => {}
                Lecture::Refuse(m) => erreur.set(Some(m)),
                Lecture::Fichier(f) => {
                    use base64::Engine;
                    erreur.set(None);
                    envoi_fichier.set(true);
                    let envoi = FichierCopiesEnvoiDto {
                        nom: f.nom,
                        contenu_base64: base64::engine::general_purpose::STANDARD.encode(&f.octets),
                    };
                    match session::client().copies_deposer_fichier(&envoi).await {
                        Ok(d) => fichiers.update(|l| l.push(d)),
                        Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                    }
                    envoi_fichier.set(false);
                    input.set_value("");
                }
            }
        });
    };

    let sites = options.sites.clone();
    let lieux = options.lieux.clone();
    let site = RwSignal::new(
        sites
            .first()
            .map(|s| s.site_id.to_string())
            .unwrap_or_default(),
    );
    let objet = RwSignal::new(String::new());
    let format = RwSignal::new("a4".to_string());
    let couleur = RwSignal::new(false);
    let recto_verso = RwSignal::new(true);
    let agrafage = RwSignal::new(false);
    let perforation = RwSignal::new(false);
    let plastification = RwSignal::new(false);
    let reliure = RwSignal::new(false);
    let consigne = RwSignal::new(String::new());
    let retrait = RwSignal::new(String::new());
    let pour_le = RwSignal::new(String::new());
    let exemplaires = RwSignal::new(String::new());
    let un_pour_moi = RwSignal::new(false);
    let oeuvre_titre = RwSignal::new(String::new());
    let oeuvre_genre = RwSignal::new("livre".to_string());
    let oeuvre_copiees = RwSignal::new(String::new());
    let oeuvre_pages = RwSignal::new(String::new());
    let cfc_confirme = RwSignal::new(false);
    let filtre = RwSignal::new(String::new());
    let lignes: Vec<(String, Ligne)> = options
        .cibles
        .iter()
        .map(|c| {
            (
                format!("{} ({} élèves)", c.libelle, c.effectif),
                Ligne {
                    classe: c.classe_id,
                    groupe: c.groupe_id,
                    coche: RwSignal::new(false),
                    nombre: RwSignal::new(c.effectif.max(1).to_string()),
                },
            )
        })
        .collect();
    let lignes = StoredValue::new(lignes);

    let saisie = move || Saisie {
        site: site.get(),
        objet: objet.get(),
        format: format.get(),
        couleur: couleur.get(),
        recto_verso: recto_verso.get(),
        agrafage: agrafage.get(),
        finitions: FinitionsCopiesDto {
            perforation: perforation.get(),
            plastification: plastification.get(),
            reliure: reliure.get(),
        },
        consigne: consigne.get(),
        retrait: retrait.get(),
        pour_le: pour_le.get(),
        cibles: lignes.with_value(|l| {
            l.iter()
                .filter(|(_, x)| x.coche.get())
                .map(|(_, x)| (x.classe, x.groupe, x.nombre.get()))
                .collect()
        }),
        exemplaires: exemplaires.get(),
        un_pour_moi: un_pour_moi.get(),
        oeuvre_titre: oeuvre_titre.get(),
        oeuvre_genre: oeuvre_genre.get(),
        oeuvre_copiees: oeuvre_copiees.get(),
        oeuvre_pages: oeuvre_pages.get(),
        cfc_confirme: cfc_confirme.get(),
    };
    let sites_annonce = sites.clone();
    let annonce = move || {
        let pages: i64 = fichiers.with(|l| l.iter().map(|f| i64::from(f.pages)).sum());
        let n = saisie().total_exemplaires();
        let id = site.get();
        sites_annonce
            .iter()
            .find(|s| s.site_id.to_string() == id)
            .filter(|_| pages > 0 && n > 0)
            .map(|s| annoncer(pages, n, couleur.get(), s).phrase())
    };
    let sites_finitions = sites.clone();
    let offert = move || {
        let id = site.get();
        sites_finitions
            .iter()
            .find(|s| s.site_id.to_string() == id)
            .cloned()
    };
    let lieux_du_site = move || {
        let id = site.get();
        let mut o = vec![(String::new(), "À préciser par la reprographie".to_string())];
        o.extend(
            lieux
                .iter()
                .filter(|l| l.site_id.to_string() == id)
                .map(|l| (l.id.to_string(), l.libelle.clone())),
        );
        o
    };
    let envoyer = move |_| {
        let s = saisie();
        match fichiers.with_untracked(|f| s.composer(f)) {
            Err(m) => erreur.set(Some(m)),
            Ok(d) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client().copies_demander(&d).await?;
                    fichiers.set(Vec::new());
                    objet.set(String::new());
                    let mut m = format!("Demande {} envoyée", r.numero);
                    if r.validation_requise {
                        m.push_str(" : la direction doit la valider");
                    }
                    if r.avertissement_delai {
                        m.push_str(". Délai court : traitée au mieux");
                    }
                    if r.avertissement_cfc {
                        m.push_str(". Attention au plafond d'extraits d'œuvres protégées");
                    }
                    m.push('.');
                    Ok(m)
                });
            }
        }
    };

    if sites.is_empty() {
        return view! {
            <Alerte niveau=Niveau::Info titre="Aucun site n'est encore déclaré : la direction le fait dans « Sites et salles »."/>
        }
        .into_any();
    }
    let options_sites: Vec<(String, String)> = sites
        .iter()
        .map(|s| (s.site_id.to_string(), s.libelle.clone()))
        .collect();
    let plusieurs_sites = options_sites.len() > 1;

    view! {
        <section aria-labelledby="cop-demander" class="classe-section">
            <h2 id="cop-demander">"Demander des copies"</h2>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="cop-fichier">"Ajouter un fichier (PDF, ou photo d'une page)"</label>
                <input id="cop-fichier" class="ui-champ__controle" type="file" accept=".pdf,.jpg,.jpeg,.png,application/pdf,image/jpeg,image/png" node_ref=champ on:change=choisir/>
            </div>
            {move || envoi_fichier.get().then(|| view! { <p role="status">"Envoi du fichier…"</p> })}
            <ul class="ui-liste" aria-label="Fichiers à imprimer">
                {move || fichiers.get().into_iter().map(|f| {
                    let id = f.id;
                    let nom = format!("Retirer {}", f.nom);
                    view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__titre">{f.nom.clone()}</span>
                            <span class="ui-liste__detail">{format!("{} page(s)", f.pages)}</span>
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=nom
                                on_click=Callback::new(move |_| {
                                    fichiers.update(|l| l.retain(|x| x.id != id));
                                    ecriture.lancer(async move {
                                        session::client().copies_retirer_fichier(id).await?;
                                        Ok("Fichier retiré.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <p class="texte-attenue">"Un fichier qui contient des données d'élèves (liste, notes) est à éviter. S'il le faut, seul l'indispensable : il est effacé après le retrait, selon le réglage du site."</p>
            <ChampTexte id="cop-objet" libelle="Titre de la demande" valeur=objet requis=true/>
            {plusieurs_sites.then(|| view! { <Selection id="cop-site" libelle="Site" valeur=site options=options_sites/> })}
            <ChampTexte id="cop-pour-le" libelle="Pour le" genre="date" valeur=pour_le requis=true/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Pour quelles classes ou quels groupes"</legend>
                <ChampTexte id="cop-filtre" libelle="Filtrer la liste" valeur=filtre/>
                <div class="ui-liste cop-cibles">
                    {lignes.with_value(|l| l.iter().enumerate().map(|(i, (nom, x))| {
                        let (nom, x) = (nom.clone(), *x);
                        let visible = {
                            let n = nom.to_lowercase();
                            move || x.coche.get() || n.contains(&filtre.get().to_lowercase())
                        };
                        view! {
                            <div hidden=move || !visible()>
                                <Case id=format!("cop-cible-{i}") libelle=nom coche=x.coche/>
                                {move || x.coche.get().then(|| view! {
                                    <ChampTexte id=format!("cop-nombre-{i}") libelle="Exemplaires" valeur=x.nombre inputmode="numeric"/>
                                })}
                            </div>
                        }
                    }).collect_view())}
                </div>
                {move || (!lignes.with_value(|l| l.iter().any(|(_, x)| x.coche.get()))).then(|| view! {
                    <ChampTexte id="cop-exemplaires" libelle="Sinon, nombre d'exemplaires" valeur=exemplaires inputmode="numeric"/>
                })}
                <Case id="cop-moi" libelle="Un exemplaire de plus pour moi" coche=un_pour_moi/>
            </fieldset>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Impression"</legend>
                <Case id="cop-couleur" libelle="En couleur" coche=couleur/>
                <Case id="cop-rv" libelle="Recto-verso" coche=recto_verso/>
                <Case id="cop-agrafe" libelle="Agrafer" coche=agrafage/>
                {move || offert().map(|s| view! {
                    {s.perforation.then(|| view! { <Case id="cop-perfo" libelle="Perforer" coche=perforation/> })}
                    {s.plastification.then(|| view! { <Case id="cop-plast" libelle="Plastifier" coche=plastification/> })}
                    {s.reliure.then(|| view! { <Case id="cop-reliure" libelle="Relier" coche=reliure/> })}
                    {s.a3.then(|| view! {
                        <Selection id="cop-format" libelle="Format" valeur=format options=vec![("a4".into(), "A4".into()), ("a3".into(), "A3".into())]/>
                    })}
                })}
                <ZoneTexte id="cop-consigne" libelle="Consigne pour la reprographie (facultatif)" valeur=consigne/>
                {move || {
                    let o = lieux_du_site();
                    (o.len() > 1).then(|| view! { <Selection id="cop-retrait" libelle="Où retirer" valeur=retrait options=o/> })
                }}
            </fieldset>
            <details>
                <summary>"Extrait d'une œuvre protégée (livre, revue)"</summary>
                <Selection id="cop-oeuvre-genre" libelle="Nature" valeur=oeuvre_genre options=vec![("livre".into(), "Livre".into()), ("revue".into(), "Revue".into())]/>
                <ChampTexte id="cop-oeuvre-titre" libelle="Titre de l'œuvre" valeur=oeuvre_titre/>
                <ChampTexte id="cop-oeuvre-copiees" libelle="Pages copiées" valeur=oeuvre_copiees inputmode="numeric"/>
                <ChampTexte id="cop-oeuvre-pages" libelle="Pages de l'œuvre" valeur=oeuvre_pages inputmode="numeric"/>
                <Case id="cop-oeuvre-confirme" libelle="Je confirme l'envoi même au-delà du plafond CFC (10 % d'un livre, 30 % d'une revue)" coche=cfc_confirme/>
            </details>
            <p role="status">{annonce}</p>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer la demande"</Bouton>
        </section>
    }
    .into_any()
}
