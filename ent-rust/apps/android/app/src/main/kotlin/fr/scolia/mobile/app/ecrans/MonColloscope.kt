package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MaColle
import fr.scolia.mobile.core.MonColloscope
import fr.scolia.mobile.core.monColloscope
import java.time.Instant

/**
 * Mon colloscope (socle 51, PBA4), étudiant de CPGE : la prochaine colle, les colles du trinôme (créneau, colleur, salle, report),
 * ma note et mon appréciation une fois la colle faite, mes crédits. Lecture seule ; jamais les notes des camarades. Le serveur
 * juge tout ; aucun cache hors ligne.
 */
@Composable
fun EcranMonColloscope(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon colloscope")
        Chargeur("mon-colloscope", modele::sessionPerdue, {
            Lecture(client.monColloscope(), false, System.currentTimeMillis())
        }) { r, _ ->
            if (r.colles.isEmpty()) {
                Text("Aucune colle dans ton colloscope pour le moment.", Modifier.testTag("colloscope-vide"))
                Text("Le colloscope apparaît ici quand l'établissement l'a publié.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            MonColloscope.trinome(r).takeIf { it.isNotEmpty() }?.let { Text(it, Modifier.testTag("colloscope-trinome")) }
            Text(MonColloscope.libelleCredits(r.credits), Modifier.testTag("colloscope-credits"), style = MaterialTheme.typography.titleMedium)
            MonColloscope.prochaine(r.colles, Instant.now())?.let { p ->
                Text("Prochaine colle", style = MaterialTheme.typography.titleMedium)
                Text("${MonColloscope.libelleJour(MonColloscope.jourDe(p))} · ${MonColloscope.titre(p)}", Modifier.testTag("colloscope-prochaine"))
            }
            MonColloscope.parJour(r.colles).forEach { j ->
                Text(j.libelle, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("colloscope-jour-${j.jour}"))
                j.colles.forEach { c -> CarteColle(c) }
            }
        }
    }
}

@Composable
private fun CarteColle(c: MaColle) {
    Card(Modifier.fillMaxWidth().testTag("ma-colle-${c.id}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(MonColloscope.titre(c), style = MaterialTheme.typography.titleMedium)
            Text(MonColloscope.detail(c), color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(MonColloscope.libelleEtat(c.etat), Modifier.testTag("ma-colle-etat-${c.id}"))
            MonColloscope.motif(c)?.let { Text("Motif : $it") }
            MonColloscope.libelleNote(c).takeIf { it.isNotEmpty() }?.let { Text(it, Modifier.testTag("ma-colle-note-${c.id}"), style = MaterialTheme.typography.titleMedium) }
            c.appreciation?.takeIf { it.isNotBlank() && c.etat == "faite" }?.let { Text(it) }
        }
    }
}

/** Écran du module (registre). */
val ecranMonColloscope = EcranDeclare(MonColloscope.MODULE) { m, _, _ -> EcranMonColloscope(m) }
