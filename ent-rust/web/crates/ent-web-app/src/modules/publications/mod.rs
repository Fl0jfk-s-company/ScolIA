//! Publications de l'établissement (socle 17, AN1b) : composer, **aperçu des destinataires**, confirmation humaine,
//! retrait avec motif ; et le fil « Informations » de qui les reçoit.
//!
//! Données : routes `/publications/*` d'`ent-api`. Le droit et la portée de l'auteur, l'audience et l'empreinte de
//! l'aperçu sont décidés par le serveur ; l'écran ne propose la publication qu'après un aperçu et une confirmation.

pub mod actions;
pub mod an6;
pub mod apercu;
pub mod attentes;
pub mod complements;
pub mod ecran;
pub mod medias;
pub mod modele;
pub mod representants;
pub mod suivi;

use ent_types::publications::{PublicationDto, PublicationFilDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Taille, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use actions::{Affichage, Corriger, Epingle, Historique, ModifierTexte, RetraitPublication};
use apercu::{ApercuOuvert, ModeApercu, PanneauApercu, SignalApercu};
use modele::{
    actions_auteur, avertissement_etat, cibles_pour, composer, etat_prise_fil, etiquettes_fil,
    libelle_nature, libelle_public, libelle_statut, lignes_etat, natures_ouvertes, peut_suivre,
    publics_ouverts, reglages_suivi, ton_statut, ActionAuteur, SaisiePublication, SaisieSuivi,
};
use suivi::{SectionFamillesNonTouchees, SuiviPublication};

/// Page de l'auteur : composer, prévisualiser, publier, programmer, soumettre, corriger, retirer ; et, pour le
/// second regard, ce qui attend sa validation.
#[component]
pub fn PagePublications() -> impl IntoView {
    let publications = LocalResource::new(|| async { session::client().publications().await });
    let a_valider =
        LocalResource::new(|| async { session::client().publications_a_valider().await });
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let moi = session::use_session().moi;
    let mon_id = Memo::new(move |_| moi.get().and_then(Result::ok).map(|m| m.user_id));
    let apercu: SignalApercu = RwSignal::new(None);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        publications.refetch();
        a_valider.refetch();
    }));
    view! {
        <Title text="Publications"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Publications de l'établissement".to_string()
            sous_titre="Une information aux familles, aux élèves ou aux personnels, lisible dans l'ENT. Rien n'est publié avant votre confirmation.".to_string()
        />
        <p>
            <a href="/web/publications/representants">"Représentants, associations, partenaires"</a>
            " · "
            <a href="/web/publications/ecrans">"Écrans d'affichage"</a>
        </p>
        <RetourEcriture ecriture=ecriture/>
        {move || match apercu.get() {
            Some(o) => view! { <PanneauApercu ouvert=o signal=apercu ecriture=ecriture/> }.into_any(),
            None => view! { <FormulairePublication classes=classes apercu=apercu ecriture=ecriture/> }.into_any(),
        }}
        <an6::AccordsAttendus ecriture=ecriture/>
        <SectionAValider a_valider=a_valider apercu=apercu ecriture=ecriture/>
        <an6::Lettre ecriture=ecriture classes=classes/>
        <an6::Delegations ecriture=ecriture/>
        <SectionFamillesNonTouchees/>
        <complements::TableauBudget/>
        <complements::PersonnelsSansCompte/>
        <medias::SectionSignalements/>
        <section class="ra-section" aria-labelledby="pub-liste">
            <h2 id="pub-liste" class="vs-section-titre">"Mes publications"</h2>
            {move || match publications.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des publications…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| publications.refetch())/>
                }
                .into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune publication" message="Préparez votre première publication ci-dessus."/>
                }
                .into_any(),
                Some(Ok(l)) => view! {
                    <ListePublications publications=l mon_id=mon_id apercu=apercu ecriture=ecriture/>
                }
                .into_any(),
            }}
        </section>
    }
}

/// Ce qui attend le second regard : réservé aux publieurs de portée établissement (le serveur refuse les autres,
/// la section reste alors absente sans bruit).
#[component]
fn SectionAValider(
    a_valider: LocalResource<Result<Vec<PublicationDto>, ApiError>>,
    apercu: SignalApercu,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        {move || match a_valider.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="pub-a-valider">
                    <h2 id="pub-a-valider" class="vs-section-titre">
                        {format!("À valider ({})", l.len())}
                    </h2>
                    <p class="texte-attenue">
                        "Lisez le texte et les destinataires, puis validez ou renvoyez à l'auteur avec un commentaire."
                    </p>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            let pour_ouvrir = p.clone();
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{p.titre.clone()}</strong>
                                        <span class="texte-attenue">
                                            {format!(" — {} · {}", libelle_nature(&p.nature), libelle_public(&p.public_vise))}
                                        </span>
                                    </div>
                                    <Bouton
                                        variante=Variante::Primaire
                                        taille=Taille::Compacte
                                        en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Examiner {}", p.titre)
                                        on_click=Callback::new(move |_| {
                                            let publication = pour_ouvrir.clone();
                                            ecriture.lancer(async move {
                                                let a = session::client().apercu_publication(id).await?;
                                                apercu.set(Some(ApercuOuvert {
                                                    publication,
                                                    mode: ModeApercu::Valideur,
                                                    apercu: a,
                                                }));
                                                Ok("Aperçu prêt : lisez avant de valider.".to_string())
                                            });
                                        })
                                    >
                                        "Examiner"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn FormulairePublication(
    classes: LocalResource<Result<Vec<ent_web_api::ClasseApi>, ent_web_api::ApiError>>,
    apercu: SignalApercu,
    ecriture: Ecriture,
) -> impl IntoView {
    let nature = RwSignal::new("annonce".to_string());
    let titre = RwSignal::new(String::new());
    let chapeau = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    let public_vise = RwSignal::new("responsables".to_string());
    let importante = RwSignal::new(false);
    let justification = RwSignal::new(String::new());
    let cible = RwSignal::new("classe".to_string());
    let classe = RwSignal::new(String::new());
    let prise = RwSignal::new(false);
    let echeance = RwSignal::new(String::new());
    let due = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    // Une note de service va aux personnels ; changer de public repart sur des destinataires qui lui conviennent.
    Effect::new(move |_| {
        if nature.get() == "note_service" {
            public_vise.set("personnels".to_string());
        }
    });
    // Missions et équipes visables (personnels) : absentes sans bruit pour qui n'y a pas droit.
    let cibles_socle6 =
        LocalResource::new(|| async { session::client().cibles_personnels().await });
    let options_cibles = move |public: &str| {
        let mut o = cibles_pour(public);
        if public == "personnels" {
            if let Some(Ok(l)) = cibles_socle6.get() {
                o.extend(l.into_iter().map(|c| {
                    let genre = if c.type_ == "mission" {
                        "Mission"
                    } else {
                        "Équipe"
                    };
                    (
                        format!("{}:{}", c.type_, c.id),
                        format!("{genre} : {}", c.libelle),
                    )
                }));
            }
        }
        o
    };
    Effect::new(move |_| {
        let choix = cibles_pour(&public_vise.get());
        let actuelle = cible.get_untracked();
        if !actuelle.contains(':') && !choix.iter().any(|(v, _)| *v == actuelle)
            || actuelle.contains(':') && public_vise.get() != "personnels"
        {
            cible.set(choix[0].0.clone());
        }
    });
    let preparer = Callback::new(move |_| {
        let saisie = SaisiePublication {
            nature: nature.get_untracked(),
            titre: titre.get_untracked(),
            chapeau: chapeau.get_untracked(),
            corps: corps.get_untracked(),
            public_vise: public_vise.get_untracked(),
            importante: importante.get_untracked(),
            justification: justification.get_untracked(),
            cible: cible.get_untracked(),
            classe_id: classe.get_untracked(),
        };
        let suivi = reglages_suivi(
            &SaisieSuivi {
                prise_connaissance: prise.get_untracked(),
                echeance: echeance.get_untracked(),
                information_due: due.get_untracked() && public_vise.get_untracked() != "personnels",
            },
            aujourdhui(),
        );
        match composer(&saisie).and_then(|b| suivi.map(|s| (b, s))) {
            Err(m) => erreur.set(Some(m)),
            Ok((body, reglages)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let mut p = session::client().creer_publication(&body).await?;
                    if reglages.prise_connaissance_requise || reglages.information_due {
                        p = session::client()
                            .regler_suivi_publication(p.id, &reglages)
                            .await?;
                    }
                    let a = session::client().apercu_publication(p.id).await?;
                    apercu.set(Some(ApercuOuvert {
                        publication: p,
                        mode: ModeApercu::Auteur,
                        apercu: a,
                    }));
                    Ok("Aperçu des destinataires prêt : vérifiez-le avant de publier.".to_string())
                });
            }
        }
    });
    view! {
        <form
            class="ra-section"
            on:submit=move |ev| {
                ev.prevent_default();
                preparer.run(());
            }
        >
            <h2 class="vs-section-titre">"Nouvelle publication"</h2>
            <Selection id="pub-nature" libelle="Nature" valeur=nature options=natures_ouvertes()/>
            <ChampTexte id="pub-titre" libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id="pub-chapeau" libelle="Chapeau (facultatif)" valeur=chapeau/>
            <ZoneTexte id="pub-corps" libelle="Texte" valeur=corps requis=true/>
            <Selection id="pub-public" libelle="Qui est informé" valeur=public_vise options=publics_ouverts()/>
            {move || view! {
                <Selection id="pub-cible" libelle="Destinataires" valeur=cible options=options_cibles(&public_vise.get())/>
            }}
            {move || (cible.get() == "classe").then(|| match classes.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "— Choisir une classe —".to_string())];
                    options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id="pub-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
            })}
            <Case id="pub-importante" libelle="Information importante (affichée en premier)" coche=importante/>
            {move || importante.get().then(|| view! {
                <ChampTexte id="pub-justification" libelle="Pourquoi est-elle importante ?" valeur=justification requis=true/>
            })}
            <Case id="pub-prise" libelle="Demander une prise de connaissance (règlement, consigne à accuser)" coche=prise/>
            {move || prise.get().then(|| view! {
                <ChampTexte id="pub-prise-echeance" libelle="À faire avant le (facultatif)" valeur=echeance genre="date"/>
            })}
            {move || (public_vise.get() != "personnels").then(|| view! {
                <Case id="pub-due" libelle="Information due : signaler les familles qui ne la lisent pas" coche=due/>
            })}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Voir les destinataires"
            </Bouton>
        </form>
    }
}

#[component]
fn ListePublications(
    publications: Vec<PublicationDto>,
    mon_id: Memo<Option<Uuid>>,
    apercu: SignalApercu,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <ul class="jvs-liste">
            {publications.into_iter().map(|p| {
                let mienne = mon_id.get_untracked() == Some(p.auteur_user_id);
                view! { <LignePublication p=p mienne=mienne apercu=apercu ecriture=ecriture/> }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn LignePublication(
    p: PublicationDto,
    mienne: bool,
    apercu: SignalApercu,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = p.id;
    let detail = format!(
        "{} · {}{}",
        libelle_nature(&p.nature),
        libelle_public(&p.public_vise),
        if p.statut == "publiee" {
            format!(
                " · {} destinataire(s), {} lue(s)",
                p.nb_destinataires, p.nb_lues
            )
        } else {
            String::new()
        }
    );
    let actions = actions_auteur(&p, mienne);
    let a = |x: ActionAuteur| actions.contains(&x);
    let avertissement = avertissement_etat(&p);
    let etat = lignes_etat(&p);
    let (ouvrir_apercu, soumettre, annuler) = (
        a(ActionAuteur::Apercu),
        a(ActionAuteur::Soumettre),
        a(ActionAuteur::AnnulerProgrammation),
    );
    let (modifier, epingler, afficher, corriger, historique, retirer) = (
        a(ActionAuteur::Modifier),
        a(ActionAuteur::Epingler),
        a(ActionAuteur::Afficher),
        a(ActionAuteur::Corriger),
        a(ActionAuteur::Historique),
        a(ActionAuteur::Retirer),
    );
    let pour_apercu = p.clone();
    // Validée par une autre personne : le même geste mène à la publication, son nom doit le dire.
    let libelle_apercu = if p.statut == "validee" {
        "Relire et publier"
    } else {
        "Voir les destinataires"
    };
    let titre_acc = p.titre.clone();
    let suivre = peut_suivre(&p.statut);
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{p.titre.clone()}</strong>
                <span class="texte-attenue">{format!(" — {detail}")}</span>
            </div>
            <Badge libelle=libelle_statut(&p.statut) ton=ton_statut(&p.statut)/>
            {avertissement.map(|m| view! { <p class="texte-attenue" role="status">{m}</p> })}
            {etat.into_iter().map(|l| view! { <p class="texte-attenue">{l}</p> }).collect_view()}
            <div class="ra-actions">
                {ouvrir_apercu.then(|| {
                    let publication = pour_apercu.clone();
                    view! {
                        <Bouton
                            variante=Variante::Secondaire
                            taille=Taille::Compacte
                            en_cours=ecriture.en_cours
                            libelle_accessible=format!("{libelle_apercu} : {titre_acc}")
                            on_click=Callback::new(move |_| {
                                let publication = publication.clone();
                                ecriture.lancer(async move {
                                    let ap = session::client().apercu_publication(id).await?;
                                    apercu.set(Some(ApercuOuvert {
                                        publication,
                                        mode: ModeApercu::Auteur,
                                        apercu: ap,
                                    }));
                                    Ok("Aperçu recalculé.".to_string())
                                });
                            })
                        >
                            {libelle_apercu}
                        </Bouton>
                    }
                })}
                {soumettre.then(|| view! {
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().soumettre_publication(id).await?;
                                Ok("Soumise : une autre personne doit la valider avant publication.".to_string())
                            });
                        })
                    >
                        "Soumettre à validation"
                    </Bouton>
                })}
                {annuler.then(|| view! {
                    <Bouton
                        variante=Variante::Secondaire
                        taille=Taille::Compacte
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().annuler_programmation_publication(id).await?;
                                Ok("Programmation annulée : rien ne partira.".to_string())
                            });
                        })
                    >
                        "Annuler la programmation"
                    </Bouton>
                })}
                {historique.then(|| view! { <Historique id=id/> })}
                {suivre.then(|| view! { <SuiviPublication p=p.clone() ecriture=ecriture/> })}
                {(p.nature == "campagne" && p.public_vise != "personnels" && (mienne || suivre)).then(|| view! {
                    <attentes::AttentesCampagne p=p.clone() ecriture=ecriture/>
                })}
            </div>
            {modifier.then(|| view! { <ModifierTexte p=p.clone() ecriture=ecriture/> })}
            <medias::MediasAuteur
                id=id
                modifiable=mienne && matches!(p.statut.as_str(), "brouillon" | "renvoyee")
                courriers=p.statut == "publiee" && p.public_vise != "personnels"
            />
            {epingler.then(|| view! { <Epingle p=p.clone() ecriture=ecriture/> })}
            {afficher.then(|| view! { <Affichage p=p.clone() ecriture=ecriture/> })}
            {corriger.then(|| view! { <Corriger p=p.clone() ecriture=ecriture/> })}
            {retirer.then(|| view! { <RetraitPublication p=p.clone() ecriture=ecriture/> })}
        </li>
    }
}

/// Fil « Informations » : ce que l'établissement m'a adressé, l'important d'abord.
#[component]
pub fn PageInformations() -> impl IntoView {
    let fil = LocalResource::new(|| async { session::client().fil_publications().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| fil.refetch()));
    view! {
        <Title text="Informations"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Informations de l'établissement".to_string()
            sous_titre="Ce que l'établissement vous a adressé.".to_string()
        />
        <p><a href="/web/mes-invitations-evenements">"Mes invitations à des événements"</a></p>
        <RetourEcriture ecriture=ecriture/>
        <an6::PreferenceResume ecriture=ecriture/>
        <LienRepresentant/>
        <attentes::SectionMesAttentes/>
        <complements::InfosDuJour/>
        <complements::Apparitions/>
        {move || match fil.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des informations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fil.refetch())/>
            }
            .into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune information" message="Rien de nouveau pour le moment."/>
            }
            .into_any(),
            Some(Ok(l)) => view! { <ListeFil lignes=l ecriture=ecriture/> }.into_any(),
        }}
    }
}

/// Lien vers la rédaction, pour le seul titulaire d'un mandat de parent.
#[component]
fn LienRepresentant() -> impl IntoView {
    let mandats =
        LocalResource::new(|| async { session::client().mes_mandats_representant().await });
    view! {
        {move || matches!(mandats.get(), Some(Ok(l)) if !l.is_empty()).then(|| view! {
            <p><a href="/web/publications/representants">"Écrire aux parents au titre de mon mandat"</a></p>
        })}
    }
}

#[component]
fn ListeFil(lignes: Vec<PublicationFilDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <ul class="jvs-liste">
            {lignes.into_iter().map(|p| {
                let id = p.id;
                let importante = p.importance == "importante";
                let (epinglee, version) = (p.epinglee, p.version);
                let lue = p.lue;
                let prise = etat_prise_fil(&p);
                let prise_a_faire = p.prise_requise && !p.prise_faite;
                let pendant_absence = p.pendant_absence;
                view! {
                    <li class="jvs-ligne">
                        <article>
                            <h2 class="vs-section-titre">{p.titre.clone()}</h2>
                            <p class="texte-attenue">{libelle_nature(&p.nature)}</p>
                            {p.chapeau.clone().map(|c| view! { <p><strong>{c}</strong></p> })}
                            <p class="texte-multiligne">{p.corps.clone()}</p>
                        </article>
                        <medias::MediasFil id=id/>
                        {etiquettes_fil(importante, epinglee, version).into_iter().map(|(l, t)| view! { <Badge libelle=l ton=t/> }).collect_view()}
                        {prise.map(|(l, t)| view! { <Badge libelle=l ton=t/> })}
                        {pendant_absence.then(|| view! { <p class="texte-attenue">"Publiée pendant votre absence."</p> })}
                        {prise_a_faire.then(|| view! {
                            <Bouton
                                variante=Variante::Primaire
                                taille=Taille::Compacte
                                en_cours=ecriture.en_cours
                                libelle_accessible=format!("Prendre connaissance de « {} »", p.titre)
                                on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().prendre_connaissance_publication(id).await?;
                                        Ok("Prise de connaissance enregistrée.".to_string())
                                    });
                                })
                            >
                                "J'ai pris connaissance"
                            </Bouton>
                        })}
                        {(!lue && !prise_a_faire).then(|| view! {
                            <Bouton
                                variante=Variante::Secondaire
                                taille=Taille::Compacte
                                en_cours=ecriture.en_cours
                                libelle_accessible=format!("Marquer « {} » comme lu", p.titre)
                                on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().marquer_publication_lue(id).await?;
                                        Ok("Marquée comme lue.".to_string())
                                    });
                                })
                            >
                                "Marquer comme lu"
                            </Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
