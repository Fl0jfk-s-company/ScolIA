//! **Réglages de l'établissement** (`/web/parametres/etablissement`) : fiche et semaine de classe,
//! paramètres communs, préréglage selon le type d'établissement, délégué à la protection des données,
//! et renvois vers les réglages propres à chaque module.
//!
//! Aucune règle ici : droits et contrôles sont jugés par `ent-api` (`/structure/*`, `/rgpd/dpo`).

pub mod modele;

use ent_types::reglages::{
    ApercuPrereglageDto, DpoDto, ParametreDto, ProfilDisciplineDto, ProfilDto,
};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{navigation, session};

use modele::{
    correspond, mention_defaut, options, options_cadre, options_contrat, options_secteur, par_rubrique,
    preparer_discipline, preparer_dpo, preparer_fiche, texte_de, valeur_saisie, SaisieFiche,
    DEGRES, JOURS,
};

#[component]
pub fn PageReglagesEtablissement() -> impl IntoView {
    view! {
        <Title text="Réglages de l'établissement"/>
        <EnTetePage
            surtitre="Paramètres".to_string()
            titre="Réglages de l'établissement".to_string()
            sous_titre="Tout fonctionne avec les valeurs de départ : ne changez que ce qui diffère chez vous.".to_string()
        />
        <SectionFiche/>
        <SectionPrereglages/>
        <SectionParametres/>
        <SectionDiscipline/>
        <SectionDpo/>
        <SectionModules/>
    }
}

#[component]
fn SectionFiche() -> impl IntoView {
    let profil = LocalResource::new(|| async { session::client().profil_etablissement().await });
    let recharger = Callback::new(move |_| profil.refetch());
    view! {
        <section class="reg-section" aria-labelledby="reg-fiche">
            <h2 id="reg-fiche">"Mon établissement"</h2>
            {move || match profil.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement de la fiche…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(p)) => view! { <Fiche lue=p recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Fiche(lue: Option<ProfilDto>, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits_moteur();
    let lecture_seule = Signal::derive(move || !droits.with(|d| d.peut_gerer_referentiel()));
    let s = SaisieFiche::depuis(lue.as_ref());
    let jamais_saisie = lue.is_none();
    let nom_officiel = RwSignal::new(s.nom_officiel);
    let nom_usage = RwSignal::new(s.nom_usage);
    let uai = RwSignal::new(s.uai);
    let secteur = RwSignal::new(s.secteur);
    let contrat = RwSignal::new(s.contrat_type);
    let degres = s.degres.map(RwSignal::new);
    let adresse = RwSignal::new(s.adresse);
    let telephone = RwSignal::new(s.telephone);
    let courriel = RwSignal::new(s.courriel);
    let departement = RwSignal::new(s.departement);
    let academie = RwSignal::new(s.academie);
    let zone = RwSignal::new(s.zone);
    let alsace = RwSignal::new(s.alsace_moselle);
    let tutelle = RwSignal::new(s.tutelle);
    let semaine = s.semaine.map(|(m, a)| (RwSignal::new(m), RwSignal::new(a)));
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let lue = StoredValue::new(lue);
    let envoyer = move || {
        let saisie = SaisieFiche {
            nom_officiel: nom_officiel.get_untracked(),
            nom_usage: nom_usage.get_untracked(),
            uai: uai.get_untracked(),
            secteur: secteur.get_untracked(),
            contrat_type: contrat.get_untracked(),
            degres: degres.map(|d| d.get_untracked()),
            adresse: adresse.get_untracked(),
            telephone: telephone.get_untracked(),
            courriel: courriel.get_untracked(),
            departement: departement.get_untracked(),
            academie: academie.get_untracked(),
            zone: zone.get_untracked(),
            alsace_moselle: alsace.get_untracked(),
            tutelle: tutelle.get_untracked(),
            semaine: semaine.map(|(m, a)| (m.get_untracked(), a.get_untracked())),
        };
        match lue.with_value(|p| preparer_fiche(&saisie, p.as_ref())) {
            Err(m) => erreur.set(Some(m)),
            Ok(dto) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .definir_profil_etablissement(&dto)
                        .await
                        .map(|_| "Fiche de l'établissement enregistrée.".to_string())
                });
            }
        }
    };
    let jours = JOURS
        .iter()
        .zip(semaine)
        .map(|((code, libelle), (matin, apres_midi))| {
            view! {
                <fieldset class="reg-jour">
                    <legend>{*libelle}</legend>
                    <Case id=format!("jour-{code}-matin") libelle="Matin" coche=matin desactive=lecture_seule/>
                    <Case id=format!("jour-{code}-am") libelle="Après-midi" coche=apres_midi desactive=lecture_seule/>
                </fieldset>
            }
        })
        .collect_view();
    let cases_degres = DEGRES
        .iter()
        .zip(degres)
        .map(|((code, libelle), coche)| {
            view! { <Case id=format!("degre-{code}") libelle=*libelle coche=coche desactive=lecture_seule/> }
        })
        .collect_view();
    view! {
        {jamais_saisie.then(|| view! {
            <Alerte niveau=Niveau::Info titre="La fiche n'a pas encore été remplie : les valeurs habituelles sont proposées."/>
        })}
        <form class="reg-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <ChampTexte id="fiche-nom" libelle="Nom officiel" valeur=nom_officiel requis=true desactive=lecture_seule/>
            <ChampTexte id="fiche-usage" libelle="Nom d'usage" valeur=nom_usage desactive=lecture_seule/>
            <ChampTexte id="fiche-uai" libelle="Code UAI" valeur=uai desactive=lecture_seule/>
            <Selection id="fiche-secteur" libelle="Secteur" valeur=secteur options=options_secteur() desactive=lecture_seule/>
            <Show when=move || secteur.get() == "prive_sous_contrat">
                <Selection id="fiche-contrat" libelle="Type de contrat" valeur=contrat options=options_contrat() desactive=lecture_seule/>
            </Show>
            <fieldset class="reg-groupe"><legend>"Niveaux accueillis"</legend>{cases_degres}</fieldset>
            <ChampTexte id="fiche-adresse" libelle="Adresse" valeur=adresse desactive=lecture_seule/>
            <ChampTexte id="fiche-tel" libelle="Téléphone" valeur=telephone genre="tel" desactive=lecture_seule/>
            <ChampTexte id="fiche-mail" libelle="Courriel de contact" valeur=courriel genre="email" desactive=lecture_seule/>
            <ChampTexte id="fiche-dep" libelle="Département" valeur=departement aide="Exemple : 69 ou 2A." desactive=lecture_seule/>
            <ChampTexte id="fiche-academie" libelle="Code académie" valeur=academie desactive=lecture_seule/>
            <ChampTexte id="fiche-zone" libelle="Zone de vacances" valeur=zone aide="A, B, C ou le territoire." desactive=lecture_seule/>
            <Case id="fiche-alsace" libelle="Régime d'Alsace-Moselle (jours fériés en plus)" coche=alsace desactive=lecture_seule/>
            <ChampTexte id="fiche-tutelle" libelle="Tutelle ou organisme gestionnaire" valeur=tutelle desactive=lecture_seule/>
            <fieldset class="reg-semaine"><legend>"Demi-journées de classe"</legend>{jours}</fieldset>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <RetourEcriture ecriture=ecriture/>
            <Show when=move || !lecture_seule.get()>
                <div class="reg-actions">
                    <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer la fiche"</Bouton>
                </div>
            </Show>
        </form>
    }
}

/// Préréglage selon le type d'établissement : aperçu d'abord, application ensuite.
#[component]
fn SectionPrereglages() -> impl IntoView {
    let droits = use_droits_moteur();
    let liste =
        LocalResource::new(|| async { session::client().prereglages_etablissement().await });
    let choix = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<ApercuPrereglageDto>);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        apercu.set(None);
        // Les autres sections relisent leurs valeurs au prochain affichage.
        liste.refetch();
    }));
    // Un autre choix invalide l'aperçu : on n'applique que ce qui a été montré.
    Effect::new(move |_| {
        let code = choix.get();
        if apercu.with_untracked(|a| a.as_ref().is_some_and(|a| a.code != code)) {
            apercu.set(None);
        }
    });
    let voir = move || {
        let code = choix.get_untracked();
        if code.is_empty() {
            erreur.set(Some("Choisissez un type d'établissement.".into()));
            return;
        }
        erreur.set(None);
        spawn_local(async move {
            match session::client()
                .prereglage_etablissement(&code, false)
                .await
            {
                Ok(a) => apercu.set(Some(a)),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    let appliquer = move || {
        let Some(code) = apercu.with_untracked(|a| a.as_ref().map(|a| a.code.clone())) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .prereglage_etablissement(&code, true)
                .await
                .map(|_| {
                    "Préréglage appliqué. Rechargez la page pour relire les valeurs.".to_string()
                })
        });
    };
    view! {
        <Show when=move || droits.with(|d| d.peut_gerer_referentiel())>
            <section class="reg-section" aria-labelledby="reg-prereglage">
                <h2 id="reg-prereglage">"Partir d'un préréglage"</h2>
                <p>"Vos réglages déjà modifiés ne sont jamais écrasés."</p>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des préréglages…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Choisir…".to_string())];
                        options.extend(l.into_iter().map(|p| (p.code, p.libelle)));
                        view! { <Selection id="reg-type" libelle="Type d'établissement" valeur=choix options=options/> }.into_any()
                    }
                }}
                <div class="reg-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| voir())>"Voir ce qui changerait"</Bouton>
                </div>
                {move || apercu.get().map(|a| view! {
                    <p>
                        {format!(
                            "{} réglage(s) seraient posés ; {} déjà modifié(s) seraient conservés.",
                            a.parametres.len(),
                            a.parametres_conserves.len(),
                        )}
                    </p>
                    <div class="reg-actions">
                        <Bouton on_click=Callback::new(move |_| appliquer())>"Appliquer ce préréglage"</Bouton>
                    </div>
                })}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <RetourEcriture ecriture=ecriture/>
            </section>
        </Show>
    }
}

#[component]
fn SectionParametres() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().parametres_etablissement().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let recherche = RwSignal::new(String::new());
    view! {
        <section class="reg-section" aria-labelledby="reg-parametres">
            <h2 id="reg-parametres">"Fonctionnement"</h2>
            <ChampTexte id="reg-recherche" libelle="Chercher un réglage" valeur=recherche genre="search" aide="Exemple : cantine, retard, SMS.".to_string()/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) => par_rubrique(&l)
                    .into_iter()
                    .map(|(titre, params)| {
                        // Masqués et non reconstruits : une saisie en cours et sa version sont gardées.
                        let visible = |cle: String, libelle: String| {
                            Memo::new(move |_| correspond(&recherche.get(), &cle, &libelle))
                        };
                        let lignes: Vec<_> = params
                            .into_iter()
                            .map(|p| (visible(p.cle.clone(), p.libelle.clone()), p))
                            .collect();
                        let montres: Vec<_> = lignes.iter().map(|(v, _)| *v).collect();
                        view! {
                            <div hidden=move || !montres.iter().any(|v| v.get())>
                                <h3>{titre}</h3>
                                {lignes
                                    .into_iter()
                                    .map(|(v, p)| view! { <div hidden=move || !v.get()><Parametre p=p/></div> })
                                    .collect_view()}
                            </div>
                        }
                    })
                    .collect_view()
                    .into_any(),
            }}
        </section>
    }
}

#[component]
fn Parametre(p: ParametreDto) -> impl IntoView {
    let droits = use_droits_moteur();
    let lecture_seule = Signal::derive(move || !droits.with(|d| d.peut_gerer_referentiel()));
    let id = format!("param-{}", p.cle.replace('.', "-"));
    let booleen = p.type_param == "booleen";
    let genre = if p.type_param == "heure" {
        "time"
    } else if p.cle.ends_with("_centimes") {
        "text"
    } else {
        "number"
    };
    let texte = RwSignal::new(texte_de(&p, &p.valeur));
    let coche = RwSignal::new(p.valeur.as_bool().unwrap_or(false));
    let erreur = RwSignal::new(None::<String>);
    // Seule cette ligne est relue après enregistrement : les saisies des autres restent.
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let libelle = p.libelle.clone();
    let aide = mention_defaut(&p);
    // « Revenir » n'a de sens que si la valeur diffère de la valeur de départ.
    let differe = RwSignal::new(p.valeur != p.defaut);
    let p = StoredValue::new(p);
    let envoyer = move |valeur: Result<serde_json::Value, String>| match valeur {
        Err(m) => erreur.set(Some(m)),
        Ok(v) => {
            erreur.set(None);
            let (cle, version) = p.with_value(|p| (p.cle.clone(), p.version));
            ecriture.lancer(async move {
                let enregistre = session::client()
                    .definir_parametre(&cle, v, version)
                    .await?;
                texte.set(texte_de(&enregistre, &enregistre.valeur));
                coche.set(enregistre.valeur.as_bool().unwrap_or(false));
                differe.set(enregistre.valeur != enregistre.defaut);
                p.set_value(enregistre);
                Ok("Réglage enregistré.".to_string())
            });
        }
    };
    let champ = if booleen {
        view! {
            <Case id=id libelle=libelle coche=coche desactive=lecture_seule/>
            <p class="reg-aide">{aide}</p>
        }
        .into_any()
    } else {
        view! { <ChampTexte id=id libelle=libelle valeur=texte genre=genre aide=aide desactive=lecture_seule/> }
            .into_any()
    };
    view! {
        <form
            class="reg-parametre"
            on:submit=move |ev| {
                ev.prevent_default();
                envoyer(p.with_value(|p| valeur_saisie(p, &texte.get_untracked(), coche.get_untracked())));
            }
        >
            {champ}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <RetourEcriture ecriture=ecriture/>
            <Show when=move || !lecture_seule.get()>
                <div class="reg-actions">
                    <Bouton soumettre=true variante=Variante::Secondaire>"Enregistrer"</Bouton>
                    {move || differe.get().then(|| view! {
                        <Bouton
                            variante=Variante::Discret
                            on_click=Callback::new(move |_| envoyer(Ok(p.with_value(|p| p.defaut.clone()))))
                        >
                            "Revenir à la valeur de départ"
                        </Bouton>
                    })}
                </div>
            </Show>
        </form>
    }
}

#[component]
fn SectionDiscipline() -> impl IntoView {
    let droits = use_droits_moteur();
    view! {
        <Show when=move || droits.with(|d| d.a("discipline.parametrer"))>
            <Discipline/>
        </Show>
    }
}

#[component]
fn Discipline() -> impl IntoView {
    let profil = LocalResource::new(|| async { session::client().profil_discipline().await });
    let recharger = Callback::new(move |_| profil.refetch());
    view! {
        <section class="reg-section" aria-labelledby="reg-discipline">
            <h2 id="reg-discipline">"Procédure disciplinaire"</h2>
            <p>"Tant que rien n'est enregistré ici, le cadre suit le secteur de la fiche établissement."</p>
            {move || match profil.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du profil disciplinaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(p)) => view! { <FormulaireDiscipline p=p recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireDiscipline(p: ProfilDisciplineDto, recharger: Callback<()>) -> impl IntoView {
    let cadre = RwSignal::new(p.cadre);
    let defense = RwSignal::new(p.delai_defense_jours.to_string());
    let jours_mode = RwSignal::new(p.jours_mode);
    let convocation = RwSignal::new(p.delai_convocation_jours.to_string());
    let alerte = RwSignal::new(p.exclusion_cours_alerte_minutes.to_string());
    let conseil = RwSignal::new(p.conseil_consultatif);
    let recours = RwSignal::new(p.recours_interne);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let envoyer = move || match preparer_discipline(
        &cadre.get_untracked(),
        &defense.get_untracked(),
        &jours_mode.get_untracked(),
        &convocation.get_untracked(),
        &alerte.get_untracked(),
        conseil.get_untracked(),
        recours.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m)),
        Ok(dto) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client()
                    .definir_profil_discipline(&dto)
                    .await
                    .map(|_| "Procédure disciplinaire enregistrée.".to_string())
            });
        }
    };
    view! {
        <form class="reg-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <Selection id="dis-cadre" libelle="Cadre" valeur=cadre options=options_cadre()/>
            <ChampTexte id="dis-defense" libelle="Délai laissé à la défense (jours)" valeur=defense genre="number"/>
            <Selection
                id="dis-jours"
                libelle="Jours comptés"
                valeur=jours_mode
                options=options(&[("ouvrables", "Ouvrables (du lundi au samedi)"), ("ouvres", "Ouvrés (du lundi au vendredi)")])
            />
            <ChampTexte id="dis-convocation" libelle="Délai de convocation du conseil (jours)" valeur=convocation genre="number"/>
            <ChampTexte id="dis-alerte" libelle="Alerte si l'élève exclu de cours n'arrive pas (minutes)" valeur=alerte genre="number"/>
            <Show when=move || cadre.get() != "eple">
                <Case id="dis-conseil" libelle="Le conseil de discipline donne un avis, le chef d'établissement décide" coche=conseil/>
            </Show>
            <Case id="dis-recours" libelle="Proposer un recours interne" coche=recours/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <RetourEcriture ecriture=ecriture/>
            <div class="reg-actions">
                <Bouton soumettre=true>"Enregistrer la procédure"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn SectionDpo() -> impl IntoView {
    let droits = use_droits_moteur();
    view! {
        <Show when=move || droits.with(|d| d.a("conformite.lire"))>
            <Dpo/>
        </Show>
    }
}

#[component]
fn Dpo() -> impl IntoView {
    let dpo = LocalResource::new(|| async { session::client().dpo().await });
    let recharger = Callback::new(move |_| dpo.refetch());
    view! {
        <section class="reg-section" aria-labelledby="reg-dpo">
            <h2 id="reg-dpo">"Délégué à la protection des données"</h2>
            <p>"Ses coordonnées figurent dans les réponses aux familles et les documents sur les données."</p>
            {move || match dpo.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du délégué…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(d)) => view! { <FormulaireDpo d=d recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireDpo(d: DpoDto, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits_moteur();
    let lecture_seule = Signal::derive(move || !droits.with(|d| d.a("conformite.gerer")));
    let nomme = d.dpo_nomme;
    let nom = RwSignal::new(d.dpo_nom.unwrap_or_default());
    let contact = RwSignal::new(d.dpo_contact.unwrap_or_default());
    let externe = RwSignal::new(d.dpo_externe.unwrap_or(false));
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let envoyer = move || match preparer_dpo(&nom.get_untracked(), &contact.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok((n, c)) => {
            erreur.set(None);
            let ext = externe.get_untracked();
            ecriture.lancer(async move {
                session::client()
                    .designer_dpo(&n, &c, ext)
                    .await
                    .map(|_| "Délégué enregistré.".to_string())
            });
        }
    };
    view! {
        {(!nomme).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Aucun délégué n'est désigné."/>
        })}
        <form class="reg-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <ChampTexte id="dpo-nom" libelle="Nom (personne ou organisme)" valeur=nom desactive=lecture_seule/>
            <ChampTexte id="dpo-contact" libelle="Courriel ou téléphone" valeur=contact desactive=lecture_seule/>
            <Case id="dpo-externe" libelle="Prestataire extérieur à l'établissement" coche=externe desactive=lecture_seule/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <RetourEcriture ecriture=ecriture/>
            <Show when=move || !lecture_seule.get()>
                <div class="reg-actions">
                    <Bouton soumettre=true>"Enregistrer le délégué"</Bouton>
                    {nomme.then(|| view! {
                        <Bouton
                            variante=Variante::Discret
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client()
                                    .retirer_dpo()
                                    .await
                                    .map(|_| "Délégué retiré.".to_string())
                            }))
                        >
                            "Retirer (fin de mission)"
                        </Bouton>
                    })}
                </div>
            </Show>
        </form>
    }
}

/// Réglages propres à un module : la page centrale y mène, le serveur reste juge du droit.
#[component]
fn SectionModules() -> impl IntoView {
    let liens = [
        (
            "Années, périodes, calendrier et classes",
            navigation::REFERENTIEL,
        ),
        (
            "Plage calme de la messagerie (remise des messages)",
            navigation::MESSAGERIE_PLAGE_CALME,
        ),
        (
            "Absences des personnels et remplacements",
            navigation::PARAMETRAGE_ABSENCES,
        ),
        (
            "Notes, moyennes et coefficients",
            navigation::REGLAGES_NOTES,
        ),
        ("Examens", navigation::EXAMENS_REGLAGES),
        (
            "Règles de sortie par niveau et régime",
            navigation::REGLES_SORTIE,
        ),
        (
            "Punitions et faits de discipline",
            navigation::CATALOGUE_DISCIPLINE,
        ),
        (
            "Autorisations demandées aux familles",
            navigation::REGLAGES_AUTORISATIONS,
        ),
        (
            "Visio, suivi des élèves et internat",
            navigation::REGLAGES_DOMAINES,
        ),
        ("Modules de l'établissement", navigation::MODULES),
        ("Restauration", navigation::REGLAGES_RESTAURATION),
        ("Sécurité et clés d'accès", navigation::SECURITE),
    ];
    view! {
        <section class="reg-section" aria-labelledby="reg-modules">
            <h2 id="reg-modules">"Réglages par domaine"</h2>
            <ul>
                {liens
                    .into_iter()
                    .map(|(libelle, adresse)| view! { <li><a href=adresse>{libelle}</a></li> })
                    .collect_view()}
            </ul>
        </section>
    }
}
