package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Cantine
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_CANTINE
import fr.scolia.mobile.core.menusCantine

/**
 * Menus de la cantine (socle 40), en lecture seule : la semaine, jour par jour, avec la semaine précédente et la
 * suivante. Seuls les menus publiés s'affichent.
 */
@Composable
fun EcranCantine(modele: AppModele) {
    val client = modele.client!!
    val aujourdhui = remember { Cantine.aujourdhui() }
    var decalage by rememberSaveable { mutableIntStateOf(0) }
    val (debut, fin) = Cantine.semaine(aujourdhui, decalage)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Menus de la cantine")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton({ decalage -= 1 }, Modifier.testTag("cantine-precedente")) { Text("Semaine précédente") }
            OutlinedButton({ decalage += 1 }, Modifier.testTag("cantine-suivante")) { Text("Semaine suivante") }
        }
        Text(Cantine.libelleSemaine(debut), style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("cantine-semaine"))
        Chargeur("menus-cantine-$debut", modele::sessionPerdue, {
            Lecture(Cantine.publies(client.menusCantine(debut, fin)), false, System.currentTimeMillis())
        }) { menus, _ ->
            if (menus.isEmpty()) Text("Aucun menu publié pour cette semaine.", Modifier.testTag("cantine-vide"))
            menus.forEach { m ->
                Titre(Cantine.libelleJour(m.jour))
                Cantine.lignes(m).forEach { Text(it, Modifier.testTag("menu-${m.jour}")) }
                HorizontalDivider()
            }
        }
        Text(Cantine.MENTION, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Écran du module (registre). */
val ecranCantine = EcranDeclare(MODULE_CANTINE) { m, _, _ -> EcranCantine(m) }
