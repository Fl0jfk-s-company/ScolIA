package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppelFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Joignables
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.QuiAppeler
import fr.scolia.mobile.core.joignables

/**
 * « Appeler la famille » sur la fiche élève (socle 4, A11). Rien n'est chargé sans demande (la consultation peut être tracée) ;
 * le serveur calcule l'ordre et les interdictions. Lecture directe, aucun numéro gardé sur l'appareil.
 */
@Composable
fun AppelerFamille(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    var motif by remember(eleveId) { mutableStateOf<String?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Appeler la famille")
        Button(onClick = { motif = AppelFamille.URGENCE }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-famille-urgence")) { Text("Urgence") }
        OutlinedButton(onClick = { motif = AppelFamille.ABSENCE }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-famille-absence")) { Text("Pour une absence") }
        motif?.let { choisi ->
            Chargeur("joignables-$eleveId-$choisi", modele::sessionPerdue, {
                Lecture(
                    try {
                        client.joignables(eleveId, choisi)
                    } catch (e: ErreurApi.Interdit) {
                        null
                    } catch (e: ErreurApi.Introuvable) {
                        null
                    },
                    false, System.currentTimeMillis(),
                )
            }) { j, _ ->
                if (j == null) Text("Information non disponible.") else OrdreAppel(j)
            }
        }
    }
}

@Composable
private fun OrdreAppel(j: Joignables) {
    val liens = LocalUriHandler.current
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        AppelFamille.avertissements(j).forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
        if (j.aNePasAppeler.isNotEmpty()) {
            Text("Ne pas appeler", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.error)
            j.aNePasAppeler.forEach { Text("${it.nom} : ${it.raison}", color = MaterialTheme.colorScheme.error) }
        }
        if (j.contacts.isEmpty()) Text(AppelFamille.MESSAGE_PERSONNE)
        j.contacts.forEach { c ->
            HorizontalDivider()
            Text("${c.rang}. ${c.nom}", style = MaterialTheme.typography.titleSmall)
            Text(AppelFamille.detail(c), style = MaterialTheme.typography.bodyMedium)
            c.mentions.forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
            if (c.plages.isNotEmpty()) Text("Joignable : ${c.plages.joinToString(" ; ")}", style = MaterialTheme.typography.bodySmall)
            AppelFamille.numeros(c).forEach { n ->
                // Un appareil sans téléphone (tablette) n'a rien pour ouvrir `tel:` : le numéro reste lisible.
                OutlinedButton(onClick = { runCatching { liens.openUri(QuiAppeler.lienTel(n)) } }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text("Appeler $n")
                }
            }
        }
    }
}
