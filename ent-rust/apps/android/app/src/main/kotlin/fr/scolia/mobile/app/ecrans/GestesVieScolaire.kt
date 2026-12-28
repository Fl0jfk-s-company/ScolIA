package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

// Morceaux communs aux gestes de vie scolaire : chercher un élève, envoyer en gérant les erreurs.

/** Recherche puis choix d'un élève ; l'élève choisi s'affiche avec « Changer ». */
@Composable
fun ChoixEleve(modele: AppModele, eleve: EleveCherche?, choisir: (EleveCherche?) -> Unit, prefixe: String) {
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    if (eleve != null) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(AccidentEleve.nomComplet(eleve), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            TextButton(onClick = { choisir(null) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Changer") }
        }
        return
    }
    OutlinedTextField(saisie, { saisie = it }, label = { Text("Nom de l'élève") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("$prefixe-recherche"))
    OutlinedButton(onClick = { terme = saisie.trim() }, enabled = saisie.trim().length >= 2, modifier = Modifier.heightIn(min = 48.dp).testTag("$prefixe-chercher")) { Text("Chercher") }
    if (terme.isNotEmpty()) Chargeur("$prefixe-eleves-$terme", modele::sessionPerdue, {
        Lecture(modele.client!!.chercherEleves(terme), false, System.currentTimeMillis())
    }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun élève trouvé.")
        liste.take(20).forEach { e ->
            Text(
                AccidentEleve.nomComplet(e),
                Modifier.fillMaxWidth().clickable(role = Role.Button) { choisir(e) }.heightIn(min = 48.dp).padding(vertical = 12.dp).testTag("$prefixe-eleve-${e.id}"),
            )
        }
    }
}

/** Exécute une écriture et traduit les erreurs communes ; renvoie `null` si tout s'est bien passé, sinon le message. */
suspend fun executerGeste(modele: AppModele, coupure: String, geste: suspend () -> Unit): String? = try {
    geste()
    null
} catch (x: ErreurApi.NonAuthentifie) {
    modele.sessionPerdue()
    null
} catch (x: ErreurApi.AppliTropAncienne) {
    MiseAJour.exiger(x.message)
    x.message
} catch (x: CancellationException) {
    throw x
} catch (x: ErreurApi.HorsLigne) {
    coupure
} catch (x: Exception) {
    x.message ?: "L'envoi a échoué."
}

/** Boîte de confirmation avant un envoi. */
@Composable
fun Confirmation(titre: String, texte: String, bouton: String, etiquette: String, annuler: () -> Unit, valider: () -> Unit) {
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = annuler,
        title = { Text(titre) },
        text = { Text(texte) },
        confirmButton = { TextButton(onClick = valider, modifier = Modifier.testTag(etiquette)) { Text(bouton) } },
        dismissButton = { TextButton(onClick = annuler) { Text("Annuler") } },
    )
}
