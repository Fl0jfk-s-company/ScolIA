package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.declarationInfirmerie

/** Lieu, horaires et téléphone de l'infirmerie (SAN-105). Une information d'appoint : rien si elle n'a pas pu être lue. */
@Composable
fun CarteInfirmerie(modele: AppModele) {
    val client = modele.client ?: return
    val lignes by produceState(emptyList<String>(), client) {
        value = try { client.declarationInfirmerie().lignes } catch (e: ErreurApi) { emptyList() }
    }
    if (lignes.isEmpty()) return
    Card(Modifier.fillMaxWidth().testTag("infirmerie-carte")) {
        Column(Modifier.padding(16.dp)) { lignes.forEach { Text(it) } }
    }
}
