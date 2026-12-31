package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RemplacementsCours
import fr.scolia.mobile.core.SollicitationCours
import fr.scolia.mobile.core.accepterRemplacement
import fr.scolia.mobile.core.accuserRemplacement
import fr.scolia.mobile.core.mesRemplacementsCours
import fr.scolia.mobile.core.refuserRemplacement
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes remplacements de cours » (une ligne dans [RegistreEcrans]). */
val ecranRemplacementsCours = EcranDeclare(RemplacementsCours.MODULE) { m, _, _ -> EcranRemplacementsCours(m) }

// Répondre à une demande de remplacement ou confirmer une désignation, en un geste. Rien en cache hors ligne.

@Composable
fun EcranRemplacementsCours(modele: AppModele) {
    var message by remember { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes remplacements de cours")
        message?.let { Text(it, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("remp-message")) }
        ChangementsAConfirmer(modele, { message = it })
        Chargeur("remplacements-cours", modele::sessionPerdue, {
            Lecture(RemplacementsCours.trier(modele.client!!.mesRemplacementsCours()), false, System.currentTimeMillis())
        }) { l, recharger ->
            if (l.isEmpty()) Text(RemplacementsCours.AUCUN, Modifier.testTag("remp-vide"))
            l.forEach { s -> CarteRemplacement(modele, s, { message = it }, recharger) }
        }
    }
}

@Composable
private fun CarteRemplacement(
    modele: AppModele,
    s: SollicitationCours,
    surMessage: (String) -> Unit,
    recharger: () -> Unit,
) {
    val portee = rememberCoroutineScope()
    var envoi by remember(s.id) { mutableStateOf(false) }
    var erreur by remember(s.id) { mutableStateOf<String?>(null) }

    fun agir(action: String, message: String, bloc: suspend (String) -> Unit) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                modele.cles.executer(RemplacementsCours.intention(action, s.id), RemplacementsCours.FAMILLE_INTENTION) { k -> bloc(k) }
                surMessage(message)
                recharger()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: ErreurApi.Refus) {
                if (e.statut == 409) {
                    surMessage(RemplacementsCours.PLUS_OUVERTE)
                    recharger()
                } else {
                    erreur = e.message ?: "L'envoi n'a pas abouti."
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'envoi n'a pas abouti."
            } finally {
                envoi = false
            }
        }
    }

    Card(Modifier.fillMaxWidth().testTag("remp-${s.id}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(RemplacementsCours.titre(s), style = MaterialTheme.typography.titleSmall)
            Text(RemplacementsCours.detail(s), style = MaterialTheme.typography.bodyMedium)
            Text(RemplacementsCours.libelleEtat(s), style = MaterialTheme.typography.bodyMedium)
            MessageErreur(erreur)
            if (RemplacementsCours.aRepondre(s)) {
                Button(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("remp-oui-${s.id}"),
                    onClick = { agir("accepter", RemplacementsCours.ACCEPTE) { k -> modele.client!!.accepterRemplacement(s.id, k) } },
                ) { Text("J'accepte") }
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("remp-non-${s.id}"),
                    onClick = { agir("refuser", RemplacementsCours.REFUSE) { k -> modele.client!!.refuserRemplacement(s.id, k) } },
                ) { Text("Je ne peux pas") }
            }
            if (RemplacementsCours.aConfirmer(s)) {
                Button(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("remp-recu-${s.id}"),
                    onClick = { agir("accuser", RemplacementsCours.ACCUSE) { k -> modele.client!!.accuserRemplacement(s.id, k) } },
                ) { Text("Bien reçu") }
            }
        }
    }
}
