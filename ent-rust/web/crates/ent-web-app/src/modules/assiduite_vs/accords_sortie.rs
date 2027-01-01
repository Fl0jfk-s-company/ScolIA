//! Autorisations permanentes de sortie : la liste des accords à revoir (nouvelle année, changement de classe
//! ou de régime, écart terminé) et la fiche d'un élève. Au-delà de la règle, la vie scolaire donne une raison
//! et une date de fin. Le serveur décide des droits et des règles.

use chrono::NaiveDate;
use ent_types::sorties::{
    AutorisationARevoirDto, AutorisationFicheDto, EnregistrerAutorisationBody,
};
use ent_types::sorties_portail::AccordClasseDto;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const JOURS: [&str; 5] = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi"];

pub fn libelle_raison(code: &str) -> &'static str {
    match code {
        "annee" => "Accord d'une année passée : à reconfirmer",
        "ecart_termine" => "L'écart accordé est terminé",
        _ => "Dépasse la règle de son niveau ou de son régime",
    }
}

pub fn libelle_creneaux(matin: bool, midi: bool, soir: bool) -> String {
    let l: Vec<&str> = [(matin, "matin"), (midi, "midi"), (soir, "soir")]
        .into_iter()
        .filter_map(|(oui, nom)| oui.then_some(nom))
        .collect();
    if l.is_empty() {
        "aucune sortie".into()
    } else {
        l.join(", ")
    }
}

#[component]
pub fn PageAccordsSortie() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let revue = LocalResource::new(|| async { session::client().accords_sortie_a_revoir().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        eleve.set(None);
        revue.refetch();
    }));
    view! {
        <Title text="Autorisations de sortie"/>
        <EnTetePage
            titre="Autorisations de sortie".to_string()
            sous_titre="Ce que chaque élève peut faire au portail, et les accords à revoir.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match eleve.get() {
            None => view! {
                <RechercheEleve
                    id="accord-eleve"
                    libelle="Élève (nom, prénom ou classe)"
                    action="Ouvrir l'accord de"
                    on_choisir=Callback::new(move |e| eleve.set(Some(e)))
                />
            }.into_any(),
            Some((id, nom)) => view! {
                <p><strong>{nom}</strong> " " <a href="#" on:click=move |ev| { ev.prevent_default(); eleve.set(None); }>"Changer d'élève"</a></p>
                <FicheAccord eleve_id=id ecriture=ecriture/>
            }.into_any(),
        }}
        <ParClasse ecriture=ecriture/>
        <h2 class="vs-section-titre">"À revoir"</h2>
        {move || match revue.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la liste…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| revue.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien à revoir" message="Tous les accords respectent les règles de cette année."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|a| view! { <LigneRevue accord=a eleve=eleve/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneRevue(
    accord: AutorisationARevoirDto,
    eleve: RwSignal<Option<(Uuid, String)>>,
) -> impl IntoView {
    let id = accord.eleve_id;
    let nom = accord.eleve_nom.clone();
    let classe = accord.classe.unwrap_or_default();
    let detail = format!(
        "Aujourd'hui : {}. Permis par la règle : {}.",
        libelle_creneaux(accord.matin, accord.midi, accord.soir),
        libelle_creneaux(accord.permis_matin, accord.permis_midi, accord.permis_soir),
    );
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{nom} {classe}")}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            <Badge libelle=libelle_raison(&accord.raison) ton=TonEtat::Avertissement/>
            <Bouton
                variante=Variante::Secondaire
                taille=Taille::Compacte
                on_click=Callback::new(move |_| eleve.set(Some((id, nom.clone()))))
            >
                "Revoir"
            </Bouton>
        </li>
    }
}

#[component]
fn FicheAccord(eleve_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().accord_sortie(eleve_id).await });
    view! {
        {move || match fiche.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'accord…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(f)) => view! { <FormulaireAccord fiche=f ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn FormulaireAccord(fiche: AutorisationFicheDto, ecriture: Ecriture) -> impl IntoView {
    let eleve_id = fiche.eleve_id;
    let permis = (fiche.permis_matin, fiche.permis_midi, fiche.permis_soir);
    let matin = RwSignal::new(fiche.matin);
    let midi = RwSignal::new(fiche.midi);
    let soir = RwSignal::new(fiche.soir);
    let interdit = RwSignal::new(fiche.interdit);
    let jours: Vec<RwSignal<bool>> = (0..JOURS.len())
        .map(|i| RwSignal::new(fiche.jours & (1 << i) != 0))
        .collect();
    let jours_form = StoredValue::new(jours.clone());
    let motif = RwSignal::new(fiche.ecart_motif.unwrap_or_default());
    let fin = RwSignal::new(
        fiche
            .ecart_jusqu_au
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let au_dela = move || {
        !interdit.get()
            && ((matin.get() && !permis.0)
                || (midi.get() && !permis.1)
                || (soir.get() && !permis.2))
    };
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        // Le samedi et le dimanche restent ouverts : l'écran ne règle que les jours de classe.
        let masque = jours_form.with_value(|j| {
            j.iter().enumerate().fold(
                96_i16,
                |m, (i, s)| if s.get_untracked() { m | (1 << i) } else { m },
            )
        });
        let corps = EnregistrerAutorisationBody {
            matin: matin.get_untracked(),
            midi: midi.get_untracked(),
            soir: soir.get_untracked(),
            interdit: interdit.get_untracked(),
            jours: masque,
            ecart_motif: Some(motif.get_untracked()).filter(|m| !m.trim().is_empty()),
            ecart_jusqu_au: NaiveDate::parse_from_str(&fin.get_untracked(), "%Y-%m-%d").ok(),
        };
        ecriture.lancer(async move {
            session::client()
                .enregistrer_accord_sortie(eleve_id, &corps)
                .await?;
            Ok("Autorisation enregistrée.".to_string())
        });
    };
    view! {
        <form on:submit=soumettre novalidate=true>
            {fiche.a_reconfirmer.then(|| view! {
                <p><Badge libelle="À reconfirmer pour cette année : rien n'est ouvert d'ici là" ton=TonEtat::Avertissement/></p>
            })}
            <p class="texte-attenue">
                {format!("Permis par la règle : {}.", libelle_creneaux(permis.0, permis.1, permis.2))}
            </p>
            <fieldset>
                <legend>"Peut sortir"</legend>
                <Case id="accord-matin" libelle="Le matin" coche=matin/>
                <Case id="accord-midi" libelle="Le midi" coche=midi/>
                <Case id="accord-soir" libelle="Le soir" coche=soir/>
            </fieldset>
            <fieldset>
                <legend>"Les jours"</legend>
                {jours.into_iter().enumerate().map(|(i, s)| view! {
                    <Case id=format!("accord-jour-{i}") libelle=JOURS[i] coche=s/>
                }).collect_view()}
            </fieldset>
            <Case id="accord-interdit" libelle="Interdiction de l'établissement : aucune sortie" coche=interdit/>
            <Show when=au_dela>
                <p role="status">"Au-delà de la règle : indiquez la raison et la date de fin."</p>
                <ChampTexte id="accord-motif" libelle="Raison" valeur=motif requis=true/>
                <ChampTexte id="accord-fin" libelle="Jusqu'au" valeur=fin genre="date" requis=true/>
            </Show>
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
    }
}

/// Une classe : qui n'a pas choisi, saisie des coupons papier, relance des familles et export.
#[component]
fn ParClasse(ecriture: Ecriture) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let choisie = RwSignal::new(None::<String>);
    let version = RwSignal::new(0u32);
    let coupons = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let c = choisie.get();
        let _ = version.get();
        async move {
            match c {
                Some(c) => session::client().accords_classe(&c).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c = classe.get_untracked().trim().to_string();
        choisie.set((!c.is_empty()).then_some(c));
    };
    let relancer = Callback::new(move |_| {
        let Some(c) = choisie.get_untracked() else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        ecriture.lancer(async move {
            let n = session::client().relancer_accords(&c).await?;
            Ok(format!("{n} famille(s) relancée(s)."))
        });
    });
    view! {
        <section aria-labelledby="accords-classe">
            <h2 id="accords-classe" class="vs-section-titre">"Par classe"</h2>
            <RetourEcriture ecriture=coupons/>
            <form on:submit=ouvrir novalidate=true>
                <ChampTexte id="accords-classe-code" libelle="Classe (ex. 3A)" valeur=classe/>
                <Bouton soumettre=true variante=Variante::Secondaire>"Afficher"</Bouton>
            </form>
            {move || match liste.get() {
                Some(Ok(Some(l))) => {
                    let sans = l.iter().filter(|a| !a.saisi && !a.interdit).count();
                    let csv = csv_accords(&l);
                    let exporter = Callback::new(move |_| {
                        let _ = crate::noyau::telechargement::enregistrer_telechargement(
                            "autorisations-sortie.csv", "text/csv", csv.as_bytes());
                    });
                    view! {
                        <p>{format!("{} élève(s), {sans} sans choix.", l.len())}</p>
                        <Bouton variante=Variante::Secondaire on_click=relancer>"Relancer les familles sans choix"</Bouton>
                        <Bouton variante=Variante::Discret on_click=exporter>"Exporter la liste (CSV)"</Bouton>
                        <ul class="ui-liste">
                            {l.into_iter().map(|a| view! { <Coupon a=a ecriture=coupons/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

/// Saisie d'un coupon papier : trois cases, un bouton ; l'interdiction et les écarts restent sur la fiche.
#[component]
fn Coupon(a: AccordClasseDto, ecriture: Ecriture) -> impl IntoView {
    let id = a.eleve_id;
    let matin = RwSignal::new(a.matin);
    let midi = RwSignal::new(a.midi);
    let soir = RwSignal::new(a.soir);
    let interdit = a.interdit;
    let saisir = Callback::new(move |_| {
        let corps = EnregistrerAutorisationBody {
            matin: matin.get_untracked(),
            midi: midi.get_untracked(),
            soir: soir.get_untracked(),
            interdit: false,
            jours: 127,
            ecart_motif: None,
            ecart_jusqu_au: None,
        };
        ecriture.lancer(async move {
            session::client()
                .enregistrer_accord_sortie(id, &corps)
                .await?;
            Ok("Coupon saisi.".to_string())
        });
    });
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__titre">{a.eleve_label}</span>
            <span class="ui-liste__detail">{if interdit { "interdit" } else if a.saisi { "choix saisi" } else { "sans choix" }}</span>
            {(!interdit).then(|| view! {
                <Case id=format!("c-matin-{id}") libelle="Matin" coche=matin/>
                <Case id=format!("c-midi-{id}") libelle="Midi" coche=midi/>
                <Case id=format!("c-soir-{id}") libelle="Soir" coche=soir/>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=saisir>"Saisir"</Bouton>
            })}
        </li>
    }
}

/// CSV (séparateur `;`) de la liste d'une classe, sans coordonnées ; les cellules commençant par un signe de formule
/// sont neutralisées.
fn csv_accords(l: &[AccordClasseDto]) -> String {
    let oui = |b: bool| if b { "oui" } else { "non" };
    let cellule = |s: &str| {
        let s = s.replace('"', "\"\"");
        if s.starts_with(['=', '+', '-', '@']) {
            format!("\"'{s}\"")
        } else {
            format!("\"{s}\"")
        }
    };
    let mut r = String::from("Élève;Choix saisi;Matin;Midi;Soir;Interdit\r\n");
    for a in l {
        r.push_str(&format!(
            "{};{};{};{};{};{}\r\n",
            cellule(&a.eleve_label),
            oui(a.saisi),
            oui(a.matin),
            oui(a.midi),
            oui(a.soir),
            oui(a.interdit)
        ));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creneaux_en_clair() {
        assert_eq!(libelle_creneaux(false, true, true), "midi, soir");
        assert_eq!(libelle_creneaux(false, false, false), "aucune sortie");
    }
}
