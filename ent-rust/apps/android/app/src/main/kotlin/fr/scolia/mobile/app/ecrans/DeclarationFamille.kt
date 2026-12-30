package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.core.DeclarationFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.MotifAccueil
import fr.scolia.mobile.core.declarerAbsenceFamille
import fr.scolia.mobile.core.motifsFamille
import kotlinx.coroutines.launch

/** « Prévenir d'une absence », aujourd'hui ou à venir. Le serveur décide des droits et du motif. */
@Composable
fun SectionPrevenirAbsence(modele: AppModele, eleveId: String, prenom: String, recharger: () -> Unit) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var ouvert by remember(eleveId) { mutableStateOf(false) }
    var motifs by remember { mutableStateOf<List<MotifAccueil>>(emptyList()) }
    var debut by remember(eleveId) { mutableStateOf("") }
    var fin by remember(eleveId) { mutableStateOf("") }
    var motif by remember(eleveId) { mutableStateOf("") }
    var commentaire by remember(eleveId) { mutableStateOf("") }
    var erreur by remember(eleveId) { mutableStateOf<String?>(null) }
    var fait by remember(eleveId) { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }

    OutlinedButton(
        onClick = { ouvert = true; fait = false; erreur = null },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("prevenir-absence"),
    ) { Text("Prévenir d'une absence") }
    if (fait) Text("L'établissement est prévenu.")

    if (ouvert) {
        LaunchedEffect(Unit) {
            try {
                motifs = client.motifsFamille()
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: Exception) {
                erreur = e.message
            }
        }
        val corps = DeclarationFamille.corps(eleveId, debut, fin, motif, commentaire)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { ouvert = false },
            title = { Text("Absence de $prenom") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState())) {
                    ChampDate("Premier jour", debut, "absence-debut") { debut = it }
                    ChampDate("Dernier jour", fin, "absence-fin") { fin = it }
                    motifs.forEach { m ->
                        TextButton(onClick = { motif = m.code }) { Text(if (motif == m.code) "✓ ${m.libelle}" else m.libelle) }
                    }
                    OutlinedTextField(commentaire, { commentaire = it.take(DeclarationFamille.COMMENTAIRE_MAX) }, label = { Text("Précision (facultatif)") })
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(enabled = corps != null && !envoi, onClick = {
                    val b = corps ?: return@TextButton
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            modele.cles.executer(DeclarationFamille.intention(b), famille = "declarer:$eleveId:") { k -> client.declarerAbsenceFamille(b, k) }
                            ouvert = false
                            fait = true
                            recharger()
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            envoi = false
                        }
                    }
                }) { Text("Envoyer") }
            },
            dismissButton = { TextButton(onClick = { ouvert = false }) { Text("Annuler") } },
        )
    }
}
