//! `/web/imports/eleves` : import d'un tableau d'élèves collé depuis un tableur, pour les
//! établissements sans export SIECLE. Aperçu d'abord ; le serveur (droit `imports.appliquer`)
//! contrôle chaque ligne, repère les élèves déjà présents et n'écrit qu'à la validation.

use ent_types::inscriptions::{ImportBody, LotImportDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, EnTetePage, Niveau, Squelette, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::import_siecle::{
    lignes_a_detailler, peut_valider, statut_ligne, ChangementsClasse, FoyersDesParents,
};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageImportEleves() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Importer des élèves"/>
        <EnTetePage
            surtitre="Démarrage de l'établissement".to_string()
            titre="Importer un tableau d'élèves".to_string()
            sous_titre="Copiez votre tableau avec sa ligne de titres, séparé par des points-virgules : nom, prenom et date_naissance sont obligatoires ; sexe, ine, classe, regime (externe, demi_pension, interne), resp1_nom, resp1_prenom, resp1_email, resp1_telephone, resp1_lien et les mêmes avec resp2 sont facultatifs.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Depot/> }.into_any(),
        }}
    }
}

#[component]
fn Depot() -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let legaux = RwSignal::new(false);
    let lot = RwSignal::new(None::<LotImportDto>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    // Toute modification du tableau ou du choix efface l'aperçu : on ne valide que ce qui a été lu.
    Effect::new(move |_| {
        contenu.track();
        legaux.track();
        lot.set(None);
    });
    let lire = move |_| {
        let corps = ImportBody {
            nom_fichier: "tableau.csv".to_string(),
            contenu: contenu.get_untracked(),
            tous_responsables_legaux: legaux.get_untracked(),
        };
        ecr.lancer(async move {
            lot.set(Some(session::client().previsualiser_import(&corps).await?));
            Ok("Tableau lu : rien n'a encore été enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section">
            <ZoneTexte id="eleves-contenu" libelle="Tableau" valeur=contenu/>
            <Case id="eleves-legaux" libelle="Sans colonne « responsable légal » : tous les responsables du tableau sont légaux".to_string() coche=legaux/>
            <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(lire)>"Voir l'aperçu"</Bouton></div>
        </section>
        {move || lot.get().map(|l| view! { <Apercu lot=l courant=lot/> })}
    }
}

#[component]
fn Apercu(lot: LotImportDto, courant: RwSignal<Option<LotImportDto>>) -> impl IntoView {
    let (detail, cachees) = lignes_a_detailler(&lot);
    let valider_ok = peut_valider(&lot);
    let lot_id = lot.id;
    let (a_creer, existants, rejets, creees, classes) = (
        lot.nb_a_creer,
        lot.nb_existantes,
        lot.nb_rejets,
        lot.nb_creees,
        lot.nb_changements_classe,
    );
    let applique = lot.statut == "applique";
    let avertissements = lot.avertissements.clone();
    let confirme = RwSignal::new(false);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let maj = Callback::new(move |l: LotImportDto| courant.set(Some(l)));
    let valider = move |_| {
        ecr.lancer(async move {
            let l = session::client().appliquer_import(lot_id).await?;
            let message = format!("{} élève(s) créé(s).", l.nb_creees);
            courant.set(Some(l));
            Ok(message)
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="eleves-apercu">
            <h2 id="eleves-apercu" class="vs-section-titre">"Aperçu : ce qui sera enregistré"</h2>
            <p>
                <strong>{a_creer}</strong>" à créer · "<strong>{existants}</strong>" déjà présents, dont "<strong>{classes}</strong>" changent de classe · "
                <strong>{rejets}</strong>" rejetés"
            </p>
            {detail.into_iter().map(|l| {
                let (lib, ton) = statut_ligne(&l.statut);
                view! {
                    <article class="pile carte">
                        <h3>{format!("Ligne {} · {} {}", l.numero, l.eleve_prenom, l.eleve_nom)}" "<Badge libelle=lib.to_string() ton=ton/></h3>
                        {(!l.motifs.is_empty()).then(|| view! { <p>{l.motifs.join(" ; ")}</p> })}
                    </article>
                }
            }).collect_view()}
            {(cachees > 0).then(|| view! { <p>{format!("{cachees} autre(s) ligne(s) non affichée(s).")}</p> })}
            {avertissements.into_iter().map(|a| view! { <Alerte niveau=Niveau::Info titre=a/> }).collect_view()}
            <ChangementsClasse lot=lot.clone() maj=maj/>
            <FoyersDesParents lot=lot maj=maj/>
            {if valider_ok {
                view! {
                    <div class="fgc-formulaire">
                        <Case id="eleves-confirme" libelle=format!("J'ai relu l'aperçu : créer {a_creer} élève(s) et changer {classes} classe(s) maintenant ; un régime manquant est aussi complété") coche=confirme/>
                        <div class="fgc-actions">
                            <Bouton en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(valider)>"Valider l'import"</Bouton>
                        </div>
                    </div>
                }.into_any()
            } else if applique {
                view! { <Alerte niveau=Niveau::Succes titre=format!("Import appliqué : {creees} élève(s) créé(s).")/> }.into_any()
            } else {
                view! { <Alerte niveau=Niveau::Info titre="Rien à créer ni à changer."/> }.into_any()
            }}
        </section>
    }
}
