package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.QuiAppeler
import fr.scolia.mobile.core.numerosTelephone

/** Déclaration de l'écran « Qui appeler ? » (une ligne dans [RegistreEcrans]). */
val ecranQuiAppeler = EcranDeclare(QuiAppeler.MODULE) { m, _, _ -> EcranQuiAppeler(m) }

/** Chercher un service ou un collègue et l'appeler d'un geste. */
@Composable
fun EcranQuiAppeler(modele: AppModele) {
    val client = modele.client!!
    val liens = LocalUriHandler.current
    var saisie by rememberSaveable { mutableStateOf("") }
    // Un appareil sans téléphone (tablette) n'a rien pour ouvrir `tel:` : on laisse le numéro à lire.
    fun appeler(numero: String) = runCatching { liens.openUri(QuiAppeler.lienTel(numero)) }

    @Composable
    fun bouton(texte: String, numero: String) {
        OutlinedButton(onClick = { appeler(numero) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text("$texte : $numero")
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Qui appeler ?")
        OutlinedTextField(
            value = saisie,
            onValueChange = { saisie = it },
            label = { Text("Qui cherchez-vous ?") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("qui-appeler-recherche"),
        )
        Chargeur(Unit, modele::sessionPerdue, { Lecture(client.numerosTelephone(), false, System.currentTimeMillis()) }) { l, _ ->
            val trouves = QuiAppeler.chercher(l, saisie)
            if (trouves.isEmpty()) Text("Aucun numéro trouvé.", modifier = Modifier.testTag("qui-appeler-vide"))
            trouves.forEach { n ->
                HorizontalDivider()
                Text(n.libelle, style = MaterialTheme.typography.titleSmall)
                n.poste?.let { Text("Poste $it", style = MaterialTheme.typography.bodySmall) }
                QuiAppeler.appelables(n).forEach { (t, num) -> bouton(t, num) }
            }
        }
        HorizontalDivider()
        Text("Urgences", style = MaterialTheme.typography.titleMedium)
        QuiAppeler.URGENCES.forEach { (t, num) -> bouton(t, num) }
    }
}
