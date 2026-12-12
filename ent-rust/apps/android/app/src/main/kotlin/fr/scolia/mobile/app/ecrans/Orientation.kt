package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ActiviteOrientation
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Orientation
import fr.scolia.mobile.core.ParticipantOrientation
import fr.scolia.mobile.core.mesActivitesOrientation
import fr.scolia.mobile.core.participantsOrientation
import fr.scolia.mobile.core.pointerOrientation
import kotlinx.coroutines.launch

/**
 * Orientation (socle 37, lot OR2) : mes activités d'orientation (forum, immersion, intervention…) et pointage de la
 * présence des élèves par l'encadrant. Plan, public, intervenants et bilan restent sur le web (D-003).
 */
@Composable
fun EcranOrientation(modele: AppModele) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf<ActiviteOrientation?>(null) }
    val a = ouverte
    if (a != null) {
        DetailOrientation(modele, a) { ouverte = null }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Orientation")
        Chargeur("orientation", modele::sessionPerdue, { Lecture(client.mesActivitesOrientation(), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune activité d'orientation ne vous est confiée pour le moment.")
            liste.forEach { act ->
                Ligne(
                    act.titre,
                    "${Orientation.plage(act.debut, act.fin)}${act.lieu?.let { " · $it" } ?: ""} · ${Orientation.libelleEtat(act.etat)}",
                    modifier = Modifier.testTag("orientation-activite"),
                )
                OutlinedButton(
                    onClick = { ouverte = act },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text("Ouvrir") }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun DetailOrientation(modele: AppModele, a: ActiviteOrientation, retour: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun pointer(p: ParticipantOrientation, presence: String) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                modele.cles.executer(Orientation.intention(a.id, p.eleveId, presence)) { k -> client.pointerOrientation(a.id, p.eleveId, presence, k) }
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                erreur = "La connexion a échoué : le pointage n'est peut-être pas parti. Touchez de nouveau le même bouton (il ne sera pas enregistré deux fois)."
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Mes activités") }
        Titre(a.titre)
        Text("${Orientation.plage(a.debut, a.fin)}${a.lieu?.let { " · $it" } ?: ""}")
        Text(Orientation.libelleEtat(a.etat), style = MaterialTheme.typography.titleSmall)
        MessageErreur(erreur)
        Chargeur(version, modele::sessionPerdue, { Lecture(client.participantsOrientation(a.id), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun participant : les élèves apparaissent après la publication de l'activité.")
            else Text(Orientation.avancement(liste), style = MaterialTheme.typography.titleSmall)
            liste.forEach { p ->
                Ligne(
                    "${p.prenom} ${p.nom}",
                    "${p.classe ?: "Classe inconnue"} · ${Orientation.libelleInscription(p.inscription)} · ${Orientation.libellePresence(p.presence)}",
                )
                if (Orientation.peutPointer(a, p)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                        Orientation.PRESENCES.forEach { v ->
                            val courant = p.presence == v
                            if (courant) {
                                Button(onClick = {}, enabled = false, modifier = Modifier.heightIn(min = 48.dp)) {
                                    Text(Orientation.libellePresence(v))
                                }
                            } else {
                                OutlinedButton(
                                    onClick = { pointer(p, v) },
                                    enabled = !envoi,
                                    modifier = Modifier.heightIn(min = 48.dp).testTag("orientation-$v"),
                                ) { Text(Orientation.libellePresence(v)) }
                            }
                        }
                    }
                }
                HorizontalDivider(Modifier.padding(vertical = 4.dp))
            }
        }
    }
}
