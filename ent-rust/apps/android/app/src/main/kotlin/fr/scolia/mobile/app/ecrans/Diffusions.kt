package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import fr.scolia.mobile.core.Diffusions
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.diffusionsRecues
import fr.scolia.mobile.core.lireDiffusion

/**
 * « Messages de l'établissement » (socle 8, N9), dans « Mes notifications », pour tous les rôles : les messages diffusés par la
 * direction, la vie scolaire ou un responsable. Le geste « Marquer comme lu » est explicite (la relance des non-lecteurs s'appuie dessus).
 */
@Composable
fun SectionDiffusionsRecues(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Chargeur("diffusions-recues-$version", modele::sessionPerdue, {
        Lecture(Diffusions.trier(modele.client!!.diffusionsRecues()), false, System.currentTimeMillis())
    }) { l, _ ->
        if (l.isEmpty()) return@Chargeur
        Text(Diffusions.titreSection(l), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp).testTag("diffusions-titre"))
        erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        l.take(20).forEach { d ->
            Card(Modifier.fillMaxWidth().testTag("diffusion-${d.diffusionId}")) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(d.titre, style = MaterialTheme.typography.titleSmall)
                    Text(d.texte, style = MaterialTheme.typography.bodyMedium)
                    if (d.luLe == null) {
                        Button(
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("diffusion-lire-${d.diffusionId}"),
                            onClick = {
                                agirUrgence(
                                    modele, portee, null, "L'action n'a pas abouti.",
                                    { modele.cles.executer(Diffusions.intentionLire(d.diffusionId)) { k -> modele.client!!.lireDiffusion(d.diffusionId, k) } },
                                    { erreur = it; version++ },
                                )
                            },
                        ) { Text("Marquer comme lu") }
                    } else {
                        Text("Lu", style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        }
    }
}
