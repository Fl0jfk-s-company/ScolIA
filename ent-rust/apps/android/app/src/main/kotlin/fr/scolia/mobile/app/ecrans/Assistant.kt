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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Assistant
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.MODULE_ASSISTANT
import fr.scolia.mobile.core.ReponseDocument
import fr.scolia.mobile.core.questionDocuments
import fr.scolia.mobile.core.rechercherDocuments
import kotlinx.coroutines.launch

/**
 * Assistant (socle 30), questions sur les documents de l'établissement : l'assistant ne répond qu'à partir des documents publiés pour
 * la personne, les sources sont toujours montrées. Rien n'est gardé (ni cache hors ligne, ni historique) ; la mention « assistant
 * automatique » est toujours visible. Le serveur juge (profil, tâche ouverte, quota).
 */
@Composable
fun EcranAssistant(modele: AppModele) {
    var message by remember { mutableStateOf(false) }
    if (message) {
        PreparerMessageAssistant(modele, retour = { message = false })
        return
    }
    val client = modele.client!!
    var question by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var reponse by remember { mutableStateOf<ReponseDocument?>(null) }
    val portee = rememberCoroutineScope()
    val erreurSaisie = Assistant.erreur(question)

    fun lancer(avecAssistant: Boolean) {
        tente = true
        if (erreurSaisie != null) return
        envoi = true
        portee.launch {
            erreur = null
            try {
                val corps = Assistant.corps(question)
                reponse = if (avecAssistant) client.questionDocuments(corps) else client.rechercherDocuments(corps)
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
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Assistant")
        Text(Assistant.MENTION, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.testTag("assistant-mention"))
        OutlinedTextField(
            question, { question = it }, label = { Text("Votre question sur les documents de l'établissement") }, minLines = 2,
            modifier = Modifier.fillMaxWidth().testTag("assistant-question"),
        )
        BoutonDictee({ question = fr.scolia.mobile.core.Dictee.ajouter(question, it) })
        Text(
            "Seule votre question est transmise, avec les extraits des documents publiés pour vous.",
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (tente && erreurSaisie != null) Text(erreurSaisie, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("assistant-erreur-saisie"))
        MessageErreur(erreur)
        Button(
            onClick = { lancer(true) }, enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-demander"),
        ) { Text("Demander à l'assistant") }
        OutlinedButton(
            onClick = { lancer(false) }, enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-chercher"),
        ) { Text("Chercher seulement") }
        OutlinedButton(
            onClick = { message = true },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("assistant-preparer-message"),
        ) { Text("Préparer un message à une famille") }
        reponse?.let { r ->
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("assistant-reponse")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(Assistant.texteReponse(r), style = MaterialTheme.typography.bodyLarge)
                    Text(Assistant.mention(r), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            Text(Assistant.resume(r), Modifier.testTag("assistant-resume"))
            r.sources.forEach { s ->
                val (titre, extrait) = Assistant.lignesSource(s)
                Column(Modifier.testTag("assistant-source-${s.id}")) {
                    Text(titre, style = MaterialTheme.typography.titleSmall)
                    if (extrait.isNotEmpty()) Text(extrait, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
    }
}

/** Écran du module (registre). */
val ecranAssistant = EcranDeclare(MODULE_ASSISTANT) { m, _, _ -> EcranAssistant(m) }
