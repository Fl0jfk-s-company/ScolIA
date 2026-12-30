package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.planningInternat
import fr.scolia.mobile.core.accuserAlerteNuit
import fr.scolia.mobile.core.alertesAAccuser
import fr.scolia.mobile.core.alertesNuit
import fr.scolia.mobile.core.libelleTemps
import fr.scolia.mobile.core.AnnonceAbsenceInternat
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Internat
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_INTERNAT_FAMILLE
import fr.scolia.mobile.core.MODULE_INTERNAT_NUIT
import fr.scolia.mobile.core.absencesInternat
import fr.scolia.mobile.core.annoncerAbsenceInternat
import fr.scolia.mobile.core.attenduNuit
import kotlinx.coroutines.launch
import java.time.LocalDate

/**
 * Internat de mon enfant (socle 41) : annoncer une absence en deux gestes (départ et nombre de nuits, puis
 * confirmation) et suivre les demandes. Le serveur juge (lien, heure limite, titulaire). Rien en cache hors ligne.
 */
@Composable
fun EcranInternatFamille(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Internat de mon enfant")
        AvecEnfants(modele) { enfant -> InternatEnfant(modele, enfant) }
        Text(Internat.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun InternatEnfant(modele: AppModele, enfant: EnfantFamille) {
    val client = modele.client!!
    Chargeur("internat-absences-${enfant.id}", modele::sessionPerdue, {
        Lecture(Internat.ordonner(client.absencesInternat(enfant.id)), false, System.currentTimeMillis())
    }) { absences, recharger ->
        PlanningDuSoir(modele, enfant)
        AnnonceAbsence(modele, enfant, recharger)
        Titre("Absences de ${enfant.prenom}")
        if (absences.isEmpty()) Text("Aucune absence d'internat annoncée.", Modifier.testTag("internat-vide"))
        absences.forEach { a ->
            Ligne(
                Internat.periode(a.duNuit, a.auNuit), Internat.libelleStatutAbsence(a.statut),
                modifier = Modifier.testTag("internat-absence-${a.id}"),
            )
            Internat.complements(a).forEach {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            HorizontalDivider()
        }
    }
}

/** INT-200 : études et activités à venir ; rien n'est affiché si l'enfant n'en a pas. */
@Composable
private fun PlanningDuSoir(modele: AppModele, enfant: EnfantFamille) {
    val client = modele.client!!
    Chargeur("internat-planning-${enfant.id}", modele::sessionPerdue, {
        Lecture(
            try {
                client.planningInternat(enfant.id).temps
            } catch (e: ErreurApi.Interdit) {
                emptyList()
            },
            false, System.currentTimeMillis(),
        )
    }) { temps, _ ->
        if (temps.isNotEmpty()) {
            Titre("Études et activités à venir")
            temps.forEach { Ligne(it.libelle, listOfNotNull(libelleTemps(it.debut), it.lieu).joinToString(" · ")) }
        }
    }
}

@Composable
private fun AnnonceAbsence(modele: AppModele, enfant: EnfantFamille, recharger: () -> Unit) {
    val client = modele.client!!
    var decalage by remember { mutableStateOf(0) }
    var nuits by remember { mutableStateOf(1) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val (du, au) = Internat.plageNuits(LocalDate.now(), decalage, nuits)
    Titre("Annoncer une absence")
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Internat.DEPARTS.forEach { (d, libelle) ->
            FilterChip(
                selected = decalage == d, onClick = { decalage = d }, label = { Text(libelle) },
                modifier = Modifier.heightIn(min = 48.dp).testTag("internat-depart-$d"),
            )
        }
        Internat.DUREES.forEach { (n, libelle) ->
            FilterChip(
                selected = nuits == n, onClick = { nuits = n }, label = { Text(libelle) },
                modifier = Modifier.heightIn(min = 48.dp).testTag("internat-duree-$n"),
            )
        }
    }
    MessageErreur(erreur)
    Button(
        onClick = { confirmer = true }, enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("internat-annoncer"),
    ) { Text("Annoncer l'absence") }
    if (confirmer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Annoncer cette absence ?") },
            text = { Text("${enfant.prenom} : ${Internat.periode(du, au)}. Le serveur vérifie l'heure limite et vos droits.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("internat-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            val c = AnnonceAbsenceInternat(enfant.id, du, au)
                            modele.cles.executer("internat-absence:${enfant.id}:$du:$au") { k -> client.annoncerAbsenceInternat(c, k) }
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            envoi = false
                            confirmer = false
                        }
                    }
                }) { Text("Annoncer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

/**
 * La nuit à l'internat, pour le surveillant : qui est attendu, dans quelle chambre. Lecture seule ; l'appel de la nuit
 * se fait dans l'écran d'appel. Un élève protégé n'est jamais nommé. Rien en cache hors ligne.
 */
@Composable
fun EcranInternatNuit(modele: AppModele) {
    val client = modele.client!!
    val nuit = LocalDate.now().toString()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Internat : la nuit du ${Internat.date(nuit)}")
        AlertesAstreinteNuit(modele)
        Chargeur("internat-attendu-$nuit", modele::sessionPerdue, {
            Lecture(client.attenduNuit(nuit), false, System.currentTimeMillis())
        }) { attendu, _ ->
            Text(Internat.resume(attendu.lignes), Modifier.testTag("internat-resume"))
            Internat.ordonnerAttendu(attendu.lignes).forEach { l ->
                Ligne(
                    Internat.nomEleve(l), Internat.emplacement(l), droite = Internat.libelleStatutAttendu(l.statut),
                    modifier = Modifier.testTag("internat-ligne-${l.eleveId}"),
                )
                HorizontalDivider()
            }
        }
    }
}

/** Alertes d'astreinte à accuser (INT-251). Sans droit ou sans réseau, rien ne s'affiche. */
@Composable
private fun AlertesAstreinteNuit(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    MessageErreur(erreur)
    Chargeur("internat-astreinte-$version", modele::sessionPerdue, {
        Lecture(alertesAAccuser(runCatching { client.alertesNuit() }.getOrNull().orEmpty()), false, System.currentTimeMillis())
    }) { alertes, _ ->
        alertes.forEach { a ->
            Text("Alerte d'astreinte en attente de votre accusé.", color = MaterialTheme.colorScheme.error)
            Button(
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("astreinte-nuit-accuser"),
                onClick = {
                    portee.launch {
                        erreur = null
                        try {
                            client.accuserAlerteNuit(a.sourceId)
                            version++
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message
                        }
                    }
                },
            ) { Text("J'accuse réception") }
        }
    }
}

/** Écrans des modules (registre). */
val ecranInternatFamille = EcranDeclare(MODULE_INTERNAT_FAMILLE) { m, _, _ -> EcranInternatFamille(m) }
val ecranInternatNuit = EcranDeclare(MODULE_INTERNAT_NUIT) { m, _, _ -> EcranInternatNuit(m) }
