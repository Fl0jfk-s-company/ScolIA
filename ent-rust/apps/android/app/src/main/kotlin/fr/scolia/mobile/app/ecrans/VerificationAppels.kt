package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_VERIFICATION_APPELS
import fr.scolia.mobile.core.SeanceSansAppel
import fr.scolia.mobile.core.VerificationAppels
import fr.scolia.mobile.core.relancerAppel
import fr.scolia.mobile.core.verificationAppelsJour
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Appels du jour (socle 12) : séances dont l'appel n'est pas fait ou pas clos, incohérences de présence, et relance du
 * professeur (après confirmation, une seule fois par geste). Le serveur juge le droit `appel.verifier`.
 */
@Composable
fun EcranVerificationAppels(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    var aRelancer by remember { mutableStateOf<Pair<SeanceSansAppel, String>?>(null) }
    var enCours by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Appels du jour")
        resultat?.let { Text(it, Modifier.testTag("appels-resultat"), style = MaterialTheme.typography.titleMedium) }
        MessageErreur(erreur)
        Chargeur("verification-appels-$version", modele::sessionPerdue, {
            Lecture(client.verificationAppelsJour(), false, System.currentTimeMillis())
        }) { v, _ ->
            Text(VerificationAppels.resume(v), Modifier.testTag("appels-resume"))
            Titre("Séances sans appel complet")
            VerificationAppels.ordonner(v.seancesSansAppel).forEach { s ->
                Card(Modifier.fillMaxWidth().testTag("appels-seance-${s.creneauId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(VerificationAppels.titre(s), style = MaterialTheme.typography.titleMedium)
                        Text(VerificationAppels.detail(s), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        Button(onClick = { aRelancer = s to v.jour }, Modifier.heightIn(min = 48.dp).testTag("appels-relancer-${s.creneauId}")) { Text("Relancer le professeur") }
                    }
                }
            }
            Titre("Incohérences")
            if (v.incoherences.isEmpty()) Text("Aucune incohérence.", Modifier.testTag("appels-incoherences-vide"))
            v.incoherences.forEach { i ->
                Column(Modifier.testTag("appels-incoherence-${i.eleveId}")) {
                    Text(VerificationAppels.nomEleve(i), style = MaterialTheme.typography.titleMedium)
                    Text(VerificationAppels.libelleIncoherence(i.kind) + " · " + i.detail, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
    }

    aRelancer?.let { (s, jour) ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!enCours) aRelancer = null },
            title = { Text("Relancer le professeur ?") },
            text = { Text("Un message part au professeur de ${VerificationAppels.titre(s)} pour qu'il fasse l'appel.") },
            confirmButton = {
                TextButton(
                    enabled = !enCours,
                    modifier = Modifier.testTag("appels-confirmer"),
                    onClick = {
                        enCours = true
                        portee.launch {
                            try {
                                erreur = null
                                modele.cles.executer(VerificationAppels.intentionRelance(s.creneauId, jour)) { k -> client.relancerAppel(s.creneauId, jour, k) }
                                resultat = "Professeur relancé."
                                aRelancer = null
                                version++
                            } catch (x: CancellationException) {
                                throw x
                            } catch (x: Exception) {
                                when (x) {
                                    is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
                                    is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(x.message)
                                    is ErreurApi.HorsLigne -> erreur = "Pas de réseau : la relance n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
                                    else -> erreur = x.message
                                }
                                aRelancer = null
                            } finally {
                                enCours = false
                            }
                        }
                    },
                ) { Text("Relancer") }
            },
            dismissButton = { TextButton(enabled = !enCours, onClick = { aRelancer = null }) { Text("Annuler") } },
        )
    }
}

/** Écran du module (registre). */
val ecranVerificationAppels = EcranDeclare(MODULE_VERIFICATION_APPELS) { m, _, _ -> EcranVerificationAppels(m) }
