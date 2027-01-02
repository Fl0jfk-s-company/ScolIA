//! Page `/web/rh/mes-bulletins` : mes bulletins validés, le détail expliqué ligne par ligne, le PDF, et qui a consulté mes bulletins.
//! Lecture seule. L'ouverture d'un détail est journalisée par le serveur ; le bulletin d'un autre salarié répond « introuvable ».

use ent_types::paie_rh16::{
    ConsultationDirectionDto, MaLigneBulletinDto, MonBulletinDto, MonBulletinResumeDto,
};
use ent_web_api::{lien_archive_mes_bulletins, lien_pdf_mon_bulletin, ApiError};
use ent_web_ui::{
    classes_bouton, AccesRefuse, Bouton, EnTetePage, EtatVide, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    euros, explication_ligne, libelle_nature, libelle_rubrique, parcours_du_net, phrase_mois,
    phrase_taux,
};
use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageMesBulletins() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mes bulletins de paie"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Mes bulletins de paie".to_string()
            sous_titre="Mes bulletins validés, expliqués ligne par ligne.".to_string()
        />
        {move || if droits.get().personnel {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().rh_mes_bulletins().await });
    let choisi = RwSignal::new(None::<Uuid>);
    view! {
        <MesAmenagementsPoste/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos bulletins…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Aucune fiche de salarié" message="Votre compte n'est rattaché à aucune fiche de salarié : adressez-vous au secrétariat des ressources humaines."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun bulletin" message="Aucun bulletin validé n'est encore disponible à votre nom."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <section class="rh-section" aria-labelledby="bul-liste">
                    <h2 id="bul-liste" class="vs-section-titre">"Mes bulletins"</h2>
                    <ul class="rh-liste">{l.into_iter().map(|b| ligne_liste(b, choisi)).collect_view()}</ul>
                </section>
                {move || choisi.get().map(|id| view! { <DetailMonBulletin id=id/> })}
            }.into_any(),
        }}
        <Remise/>
        <Consultations/>
    }
}

fn ligne_liste(b: MonBulletinResumeDto, choisi: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = b.id;
    let titre = format!("Bulletin de {}", phrase_mois(b.annee, b.mois));
    let resume = format!(
        "Net à payer {} (brut {})",
        euros(b.net_a_payer_centimes),
        euros(b.brut_centimes)
    );
    view! {
        <li class="rh-carte">
            <strong>{titre}</strong>
            <span>{resume}</span>
            <span class="texte-attenue">{format!("N° {}", b.numero)}</span>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                choisi.set(if choisi.get_untracked() == Some(id) { None } else { Some(id) });
            })>
                {move || if choisi.get() == Some(id) { "Masquer le détail" } else { "Voir le détail" }}
            </Bouton>
        </li>
    }
}

/// Le détail de mon bulletin : chargé à l'ouverture (le serveur journalise la lecture).
#[component]
fn DetailMonBulletin(id: Uuid) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().rh_mon_bulletin(id).await });
    view! {
        <section class="rh-section" aria-labelledby="bul-detail" aria-live="polite">
            <h2 id="bul-detail" class="vs-section-titre">"Détail du bulletin"</h2>
            {move || match detail.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement du bulletin…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(b)) => {
                    let lien = lien_pdf_mon_bulletin(b.resume.id);
                    view! {
                        <DetailBulletin bulletin=b/>
                        <p><a class=classes_bouton(Variante::Secondaire, Taille::Normale) href=lien download="bulletin.pdf">"Télécharger le PDF"</a></p>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Mon bulletin expliqué : du brut au net, puis chaque ligne en langage simple.
#[component]
fn DetailBulletin(bulletin: MonBulletinDto) -> impl IntoView {
    let titre = format!(
        "Bulletin de {} (n° {})",
        phrase_mois(bulletin.resume.annee, bulletin.resume.mois),
        bulletin.resume.numero
    );
    let parcours = parcours_du_net(&bulletin);
    let net_social = format!("Net social : {}", euros(bulletin.net_social_centimes));
    let net_imposable = format!("Net imposable : {}", euros(bulletin.net_imposable_centimes));
    let impot = format!(
        "Taux d'impôt à la source appliqué : {}",
        phrase_taux(bulletin.pas_taux_pm)
    );
    view! {
        <h3 class="vs-section-titre">{titre}</h3>
        <ol class="rh-pieces" aria-label="Du brut au net">
            {parcours.into_iter().map(|p| view! { <li>{p}</li> }).collect_view()}
        </ol>
        <p class="texte-attenue">{net_social}" · "{net_imposable}" · "{impot}</p>
        <TableLignes lignes=bulletin.lignes/>
    }
}

/// Les lignes d'un bulletin, chacune avec son explication.
#[component]
pub fn TableLignes(lignes: Vec<MaLigneBulletinDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau">
            <caption class="texte-attenue">"Chaque ligne du bulletin, avec son explication"</caption>
            <thead>
                <tr>
                    <th scope="col">"Rubrique"</th>
                    <th scope="col">"Nature"</th>
                    <th scope="col">"Base"</th>
                    <th scope="col">"Taux"</th>
                    <th scope="col">"Montant"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.iter().map(|l| {
                    let taux = l.taux_sal_pm.map(phrase_taux).unwrap_or_else(|| "—".to_string());
                    view! {
                        <tr>
                            <th scope="row">{libelle_rubrique(&l.rubrique)}</th>
                            <td>{libelle_nature(&l.nature)}</td>
                            <td>{euros(l.base_centimes)}</td>
                            <td>{taux}</td>
                            <td>{euros(l.montant_sal_centimes)}</td>
                        </tr>
                        <tr>
                            <td colspan="5" class="texte-attenue">{explication_ligne(l)}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

/// Mon choix de remise (électronique ou papier) et l'archive de mes bulletins, à emporter à mon départ.
#[component]
fn Remise() -> impl IntoView {
    let choix = LocalResource::new(|| async { session::client().rh_mon_opposition().await });
    let envoi = RwSignal::new(false);
    let echec = RwSignal::new(None::<String>);
    let definir = move |opposition: bool| {
        if envoi.get_untracked() {
            return;
        }
        envoi.set(true);
        echec.set(None);
        leptos::task::spawn_local(async move {
            match session::client()
                .rh_definir_mon_opposition(opposition)
                .await
            {
                Ok(_) => choix.refetch(),
                Err(e) => echec.set(Some(e.message_utilisateur())),
            }
            envoi.set(false);
        });
    };
    view! {
        <section class="rh-section" aria-labelledby="bul-remise">
            <h2 id="bul-remise" class="vs-section-titre">"Remise de mes bulletins"</h2>
            {move || match choix.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de votre choix…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/> }.into_any(),
                Some(Ok(o)) => {
                    let oppose = o.opposition;
                    let phrase = if oppose {
                        "Vous vous opposez au bulletin électronique : votre employeur vous remet un bulletin papier. Ceux déjà déposés restent consultables."
                    } else {
                        "Vos bulletins sont déposés sous forme électronique dans « Mes documents ». Vous pouvez vous y opposer à tout moment."
                    };
                    view! {
                        <p>{phrase}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| definir(!oppose))>
                            {if oppose { "Revenir au bulletin électronique" } else { "Demander le bulletin papier" }}
                        </Bouton>
                        <p><a class=classes_bouton(Variante::Secondaire, Taille::Normale) href=lien_archive_mes_bulletins() download="bulletins.zip">"Télécharger tous mes bulletins (archive)"</a></p>
                    }.into_any()
                }
            }}
            <p role="alert">{move || echec.get()}</p>
        </section>
    }
}

/// Transparence : qui, à la direction, a consulté mes bulletins, quand et pourquoi.
#[component]
fn Consultations() -> impl IntoView {
    let l = LocalResource::new(|| async {
        session::client().rh_consultations_de_mes_bulletins().await
    });
    view! {
        <section class="rh-section" aria-labelledby="bul-consultations">
            <h2 id="bul-consultations" class="vs-section-titre">"Consultations de mes bulletins par la direction"</h2>
            <p class="texte-attenue">"La direction ne lit un bulletin qu'au cas par cas, avec un motif : chaque consultation est notée ici."</p>
            {move || match l.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des consultations…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! { <EtatVide titre="Aucune consultation" message="Personne n'a consulté vos bulletins."/> }.into_any(),
                Some(Ok(v)) => view! { <ul class="rh-liste">{v.into_iter().map(vue_consultation).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

fn vue_consultation(c: ConsultationDirectionDto) -> impl IntoView {
    let quand = a_paris(c.consulte_le)
        .format("%d/%m/%Y à %H:%M")
        .to_string();
    view! {
        <li class="rh-carte">
            <strong>{format!("Bulletin n° {}", c.numero)}</strong>
            <span>{format!("Consulté le {quand} par {}", c.consulte_par)}</span>
            <span class="texte-attenue">{format!("Motif : {}", c.motif)}</span>
        </li>
    }
}

/// RHP-202 : le salarié lit les aménagements de son poste ; rien ne s'affiche s'il n'y en a pas.
#[component]
fn MesAmenagementsPoste() -> impl IntoView {
    let miens =
        LocalResource::new(|| async { session::client().rh_mes_amenagements_poste().await.ok() });
    view! {
        {move || miens.get().flatten().filter(|l| !l.is_empty()).map(|l| {
            let lignes = l.iter().map(crate::modules::paie_sante_securite::phrase_amenagement).collect::<Vec<_>>();
            view! {
                <section aria-labelledby="mes-amenagements-poste">
                    <h2 id="mes-amenagements-poste" class="vs-section-titre">"Aménagements de mon poste"</h2>
                    <ul>{lignes.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                </section>
            }
        })}
    }
}
