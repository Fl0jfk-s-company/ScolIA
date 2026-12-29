package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AlerteMobile
import fr.scolia.mobile.core.Apprentissage
import fr.scolia.mobile.core.ContratSuiviMobile
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MonContrat
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.JourAlternance
import fr.scolia.mobile.core.alertesApprentissage
import fr.scolia.mobile.core.contratsSuivis
import fr.scolia.mobile.core.mesContratsApprentissage
import fr.scolia.mobile.core.PeriodeStatutMobile
import fr.scolia.mobile.core.monCalendrierAlternance
import fr.scolia.mobile.core.monStatutApprenant
import fr.scolia.mobile.core.monLivret
import fr.scolia.mobile.core.RecapEmployeurMobile
import fr.scolia.mobile.core.mesRecapsEmployeur
import fr.scolia.mobile.core.signalerRecapEmployeur
import kotlinx.coroutines.launch

// Apprentissage (socle 51), lecture seule : l'apprenti suit son contrat, ses visites, ses entretiens et son livret ; le formateur voit
// les contrats suivis et les alertes. Aucune saisie ici : tout ce qui écrit reste sur le web (D-003). 403 et 404 sans oracle.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> sansOracle(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

@Composable
fun EcranApprentissage(modele: AppModele, profil: Profil) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Apprentissage")
        if (profil == Profil.PERSONNEL) Suivi(modele) else MesContrats(modele)
    }
}

@Composable
private fun MesContrats(modele: AppModele) {
    val client = modele.client!!
    val aujourdhui = java.time.LocalDate.now()
    SectionMaBourse(modele)
    Text("Mon statut", style = MaterialTheme.typography.titleSmall)
    Chargeur("apprentissage-mon-statut", modele::sessionPerdue, { directe(sansOracle<List<PeriodeStatutMobile>>(emptyList()) { client.monStatutApprenant() }) }) { periodes, _ ->
        if (periodes.isEmpty()) Text("Aucun statut daté pour le moment.")
        periodes.forEach { p -> Ligne(Apprentissage.libelleStatut(p.statut), Apprentissage.libellePeriode(dateFr(p.du), p.au?.let { dateFr(it) })) }
    }
    Text("Mon calendrier d'alternance (30 jours)", style = MaterialTheme.typography.titleSmall)
    Chargeur("apprentissage-calendrier-$aujourdhui", modele::sessionPerdue, {
        directe(sansOracle<List<JourAlternance>>(emptyList()) { client.monCalendrierAlternance(aujourdhui.toString(), aujourdhui.plusDays(30).toString()) })
    }) { jours, _ ->
        if (jours.isEmpty()) Text("Aucun calendrier publié pour le moment.")
        jours.forEach { j -> Ligne(dateFr(j.jour), null, droite = Apprentissage.libelleLieu(j.lieu)) }
    }
    MesRecaps(modele)
    Chargeur("apprentissage-mes-contrats", modele::sessionPerdue, { directe(sansOracle<List<MonContrat>>(emptyList()) { client.mesContratsApprentissage() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun contrat d'apprentissage.")
        liste.forEach { c -> UnContrat(modele, c) }
    }
}

/** Ce qui part à l'employeur : l'apprenti le voit avant l'envoi et peut signaler une erreur. */
@Composable
private fun MesRecaps(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    Text("Envoyé à mon employeur", style = MaterialTheme.typography.titleSmall)
    Chargeur("apprentissage-recaps-$version", modele::sessionPerdue, { directe(sansOracle<List<RecapEmployeurMobile>>(emptyList()) { client.mesRecapsEmployeur() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun récapitulatif pour le moment.")
        liste.forEach { r -> UnRecap(modele, r) { version++ } }
    }
}

@Composable
private fun UnRecap(modele: AppModele, r: RecapEmployeurMobile, apres: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var texte by remember(r.id) { mutableStateOf("") }
    var message by remember(r.id) { mutableStateOf<String?>(null) }
    Ligne("Semaine du ${dateFr(r.du)}", Apprentissage.libelleRecap(r))
    if (r.lignes.isEmpty()) Text("Aucune absence.")
    r.lignes.forEach { l ->
        Ligne("${dateFr(l.jour)} ${Apprentissage.libelleDemiJournee(l.periode)}", "${l.minutesManquees} min", droite = if (l.justifiee) "Justifiée" else "Non justifiée")
    }
    if (r.valideLe == null) {
        OutlinedTextField(value = texte, onValueChange = { if (it.length <= 500) texte = it }, label = { Text("Signaler une erreur") })
        Button(enabled = texte.isNotBlank(), onClick = {
            portee.launch {
                try {
                    client.signalerRecapEmployeur(r.id, texte.trim())
                    message = "Erreur signalée."
                    apres()
                } catch (e: ErreurApi) {
                    message = "Le signalement n'a pas pu être envoyé."
                }
            }
        }) { Text("Envoyer") }
    }
    message?.let { Text(it) }
}

@Composable
private fun UnContrat(modele: AppModele, c: MonContrat) {
    val client = modele.client!!
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Ligne(c.diplomeCode, "du ${dateFr(c.debut)} au ${dateFr(c.fin)}", droite = Apprentissage.libelleEtatContrat(c.etat))
        Text("Visites en entreprise", style = MaterialTheme.typography.titleSmall)
        if (c.visites.isEmpty()) Text("Aucune visite prévue.")
        c.visites.forEach { v -> Ligne(dateFr(v.prevueLe), v.lieu?.takeIf { it.isNotBlank() }, droite = Apprentissage.libelleEtatVisite(v.etat)) }
        Text("Entretiens tripartites", style = MaterialTheme.typography.titleSmall)
        if (c.entretiens.isEmpty()) Text("Aucun entretien.")
        c.entretiens.forEach { e -> Ligne(dateFr(e.tenuLe), Apprentissage.libelleEntretien(e)) }
        Text("Mon livret", style = MaterialTheme.typography.titleSmall)
        Chargeur("apprentissage-livret-${c.id}", modele::sessionPerdue, { directe(sansOracle(emptyList()) { client.monLivret(c.id) }) }) { lignes, _ ->
            if (lignes.isEmpty()) Text("Le livret est vide.")
            lignes.forEach { l ->
                Ligne("${l.elementLibelle} (${Apprentissage.libelleRole(l.role)})", "${dateFr(l.observeLe)} — ${l.appreciation}", droite = Apprentissage.niveau(l.niveau))
            }
        }
        HorizontalDivider(Modifier.padding(top = 4.dp))
    }
}

@Composable
private fun Suivi(modele: AppModele) {
    val client = modele.client!!
    Text("Alertes à traiter", style = MaterialTheme.typography.titleSmall)
    Chargeur("apprentissage-alertes", modele::sessionPerdue, { directe(sansOracle<List<AlerteMobile>>(emptyList()) { client.alertesApprentissage() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune alerte ouverte.")
        liste.forEach { a -> Ligne(Apprentissage.libelleNature(a.nature), a.description) }
    }
    Text("Apprentis suivis", style = MaterialTheme.typography.titleSmall)
    Chargeur("apprentissage-suivis", modele::sessionPerdue, { directe(sansOracle<List<ContratSuiviMobile>>(emptyList()) { client.contratsSuivis() }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun contrat suivi.")
        liste.forEach { c -> Ligne("${c.prenom} ${c.nom}", "${c.diplomeCode} — du ${dateFr(c.debut)} au ${dateFr(c.fin)}", droite = Apprentissage.libelleEtatContrat(c.etat)) }
    }
}
