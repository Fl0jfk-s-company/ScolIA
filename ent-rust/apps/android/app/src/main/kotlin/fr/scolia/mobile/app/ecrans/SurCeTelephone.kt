package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.mesBaux

/** MB7 : « ce qui est sur le téléphone » (données autorisées hors ligne, jusqu'à quand, gestes non envoyés, tout effacer). */
@Composable
fun SectionSurCeTelephone(modele: AppModele) {
    val client = modele.client ?: return
    var confirmer by remember { mutableStateOf(false) }
    var efface by remember { mutableStateOf(false) }
    Titre("Sur ce téléphone")
    val attente = modele.gestesNonEnvoyes()
    if (attente > 0) Text("$attente geste(s) enregistré(s) sur ce téléphone, pas encore envoyé(s).")
    Chargeur("baux-$efface", modele::sessionPerdue, { Lecture(client.mesBaux(), false, System.currentTimeMillis()) }) { baux, _ ->
        if (baux.isEmpty()) Text("Aucune donnée autorisée hors ligne.")
        baux.forEach { b ->
            Ligne(b.libelle, "jusqu'au ${dateFr(b.expireLe)}")
            HorizontalDivider()
        }
    }
    OutlinedButton(onClick = { confirmer = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("tout-effacer")) {
        Text("Effacer les données de ce téléphone")
    }
    if (confirmer) {
        AlertDialog(
            onDismissRequest = { confirmer = false },
            title = { Text("Effacer les données ?") },
            text = {
                Text(
                    "Les lectures gardées hors ligne sont effacées." +
                        if (attente > 0) " Attention : $attente geste(s) non envoyé(s) seront perdus." else "",
                )
            },
            confirmButton = {
                TextButton(onClick = { modele.effacerHorsLigne(); confirmer = false; efface = !efface }) { Text("Effacer") }
            },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}
