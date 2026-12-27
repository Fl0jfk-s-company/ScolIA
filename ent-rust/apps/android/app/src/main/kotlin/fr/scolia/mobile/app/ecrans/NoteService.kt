package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ApercuNote
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.NoteService
import fr.scolia.mobile.core.apercuNoteService
import fr.scolia.mobile.core.creerNoteService
import fr.scolia.mobile.core.modifierNoteService
import fr.scolia.mobile.core.publierNoteService
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Note de service » (une ligne dans [RegistreEcrans]). */
val ecranNoteService = EcranDeclare(NoteService.MODULE) { m, _, _ -> EcranNoteService(m) }

/** Rédiger, voir qui recevra, puis publier après confirmation. Le texte reste à l'écran tant que rien n'est publié. */
@Composable
fun EcranNoteService(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var titre by remember { mutableStateOf("") }
    var corps by remember { mutableStateOf("") }
    var choix by remember { mutableStateOf(emptySet<String>()) }
    var brouillon by remember { mutableStateOf<String?>(null) }
    var apercu by remember { mutableStateOf<ApercuNote?>(null) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var tente by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var publiee by remember { mutableStateOf(false) }

    fun lancer(echec: String, bloc: suspend () -> Unit) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                bloc()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: echec
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Note de service")
        if (publiee) Text("Note publiée.", Modifier.testTag("note-publiee"))
        OutlinedTextField(
            titre, { titre = it; apercu = null; publiee = false },
            Modifier.fillMaxWidth().testTag("note-titre"), enabled = !envoi, label = { Text("Titre") },
        )
        OutlinedTextField(
            corps, { corps = it; apercu = null; publiee = false },
            Modifier.fillMaxWidth().testTag("note-corps"), enabled = !envoi, label = { Text("Texte") }, minLines = 6,
        )
        NoteService.PUBLICS.forEach { (type, libelle) ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("note-public-$type")
                    .toggleable(type in choix, enabled = !envoi, role = Role.Checkbox) {
                        choix = NoteService.basculer(choix, type)
                        apercu = null
                        publiee = false
                    },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(type in choix, onCheckedChange = null)
                Text(libelle)
            }
        }
        val manque = NoteService.erreur(titre, corps, choix)
        if (tente && manque != null) MessageErreur(manque)
        erreur?.let { MessageErreur(it) }
        Button(
            {
                tente = true
                if (manque == null) lancer("Aperçu impossible.") {
                    val existant = brouillon
                    val id = modele.cles.executer(NoteService.intention(existant, titre, corps, choix)) { k ->
                        if (existant == null) client.creerNoteService(titre, corps, choix, k)
                        else client.modifierNoteService(existant, titre, corps, choix, k)
                    }.id
                    brouillon = id
                    apercu = client.apercuNoteService(id)
                }
            },
            Modifier.heightIn(min = 48.dp).testTag("note-apercu"),
            enabled = !envoi,
        ) { Text("Voir les destinataires") }
        apercu?.let { a ->
            Text(NoteService.resume(a), Modifier.testTag("note-destinataires"))
            Button(
                { confirmer = true },
                Modifier.heightIn(min = 48.dp).testTag("note-publier"),
                enabled = !envoi && a.nbDestinataires > 0,
            ) { Text("Publier") }
        }
    }

    val a = apercu
    val id = brouillon
    if (confirmer && a != null && id != null) {
        AlertDialog(
            onDismissRequest = { confirmer = false },
            properties = DIALOGUE_SECURISE,
            title = { Text("Publier la note ?") },
            text = { Text("${titre.trim()} — ${NoteService.resume(a)}") },
            confirmButton = {
                TextButton({
                    confirmer = false
                    lancer("Note non publiée.") {
                        try {
                            modele.cles.executer("note-publier:$id:${a.empreinte}:${a.nbDestinataires}") { k ->
                                client.publierNoteService(id, a, k)
                            }
                        } catch (e: ErreurApi) {
                            // Aperçu périmé ou refus : à refaire avant de publier.
                            apercu = null
                            throw e
                        }
                        titre = ""
                        corps = ""
                        choix = emptySet()
                        brouillon = null
                        apercu = null
                        tente = false
                        publiee = true
                    }
                }) { Text("Confirmer") }
            },
            dismissButton = { TextButton({ confirmer = false }) { Text("Annuler") } },
        )
    }
}
