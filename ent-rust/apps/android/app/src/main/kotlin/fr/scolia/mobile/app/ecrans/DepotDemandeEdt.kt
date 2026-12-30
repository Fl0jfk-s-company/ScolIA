package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.DemandesEdt
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SeanceEdtJour
import fr.scolia.mobile.core.deposerDemandeEdt
import fr.scolia.mobile.core.sallesEdt
import fr.scolia.mobile.core.seancesEdtDuJour
import java.time.LocalDate
import kotlinx.coroutines.launch

// « Nouvelle demande » : le professeur part d'un de ses cours d'un jour donné. Le serveur refait tous les contrôles.

@Composable
fun NouvelleDemandeEdt(modele: AppModele, moi: String, surMessage: (String) -> Unit, deposee: () -> Unit) {
    var ouvert by remember { mutableStateOf(false) }
    if (!ouvert) {
        OutlinedButton(
            onClick = { ouvert = true },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-nouvelle"),
        ) { Text("Demander un changement sur un de mes cours") }
        return
    }

    val portee = rememberCoroutineScope()
    var jour by remember { mutableStateOf(LocalDate.now().toString()) }
    var seance by remember { mutableStateOf<SeanceEdtJour?>(null) }
    var nature by remember { mutableStateOf("") }
    var nouveauJour by remember { mutableStateOf("") }
    var debut by remember { mutableStateOf("") }
    var fin by remember { mutableStateOf("") }
    var salle by remember { mutableStateOf<String?>(null) }
    var jourCollegue by remember { mutableStateOf("") }
    var collegue by remember { mutableStateOf<String?>(null) }
    var raison by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }

    fun envoyer() {
        val (corps, manque) = DemandesEdt.formerDepot(nature, seance?.id, nouveauJour, debut, fin, salle, collegue, raison)
        if (corps == null) {
            erreur = manque
            return
        }
        envoi = true
        portee.launch {
            erreur = null
            try {
                val r = modele.cles.executer(DemandesEdt.intentionDepot(corps), DemandesEdt.FAMILLE_INTENTION) { k ->
                    modele.client!!.deposerDemandeEdt(corps, k)
                }
                surMessage(DemandesEdt.libelleDepot(r))
                ouvert = false
                deposee()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'envoi n'a pas abouti."
            } finally {
                envoi = false
            }
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Nouvelle demande", style = MaterialTheme.typography.titleMedium)
        ChampDate("Jour du cours", jour, "edt-jour") { jour = it; seance = null; collegue = null }
        Chargeur("edt-mes-cours:$jour", modele::sessionPerdue, {
            Lecture(modele.client!!.seancesEdtDuJour(jour, profUserId = moi), false, System.currentTimeMillis())
        }) { l, _ ->
            if (l.isEmpty()) Text(DemandesEdt.PAS_DE_COURS)
            l.forEach { s ->
                Choix(DemandesEdt.ligneSeance(s), seance?.id == s.id, "edt-cours-${s.id}") { seance = s; collegue = null }
            }
        }
        DemandesEdt.NATURES_DEPOT.forEach { n ->
            Choix(DemandesEdt.libelleNature(n), nature == n, "edt-nature-$n") { nature = n }
        }
        when (nature) {
            "deplacement", "rattrapage" -> {
                ChampDate("Nouveau jour", nouveauJour, "edt-nouveau-jour") { nouveauJour = it }
                OutlinedTextField(debut, { debut = it }, label = { Text("Début (ex. 08:00)") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("edt-debut"))
                OutlinedTextField(fin, { fin = it }, label = { Text("Fin") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("edt-fin"))
            }
            "salle" -> Chargeur("edt-salles", modele::sessionPerdue, {
                Lecture(modele.client!!.sallesEdt(), false, System.currentTimeMillis())
            }) { l, _ ->
                l.forEach { s -> Choix(s.libelle, salle == s.id, "edt-salle-${s.id}") { salle = s.id } }
            }
            "echange" -> {
                ChampDate("Jour du cours du collègue (même classe)", jourCollegue, "edt-jour-collegue") { jourCollegue = it; collegue = null }
                val classe = seance?.classeId
                if (classe == null || jourCollegue.isEmpty()) {
                    Text(DemandesEdt.PAS_DE_COURS_COLLEGUE)
                } else {
                    Chargeur("edt-collegue:$classe:$jourCollegue", modele::sessionPerdue, {
                        val l = modele.client!!.seancesEdtDuJour(jourCollegue, classeId = classe).filter { it.profUserId != moi }
                        Lecture(l, false, System.currentTimeMillis())
                    }) { l, _ ->
                        if (l.isEmpty()) Text(DemandesEdt.PAS_DE_COURS_COLLEGUE)
                        l.forEach { s -> Choix(DemandesEdt.ligneSeance(s), collegue == s.id, "edt-collegue-${s.id}") { collegue = s.id } }
                    }
                }
            }
        }
        OutlinedTextField(
            raison, { raison = it.take(DemandesEdt.MOTIF_MAX) }, label = { Text("Pourquoi (facultatif)") },
            modifier = Modifier.fillMaxWidth().testTag("edt-raison"),
        )
        MessageErreur(erreur)
        Button(onClick = { envoyer() }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("edt-envoyer")) {
            Text("Envoyer la demande")
        }
    }
}

@Composable
private fun Choix(libelle: String, choisi: Boolean, tag: String, surChoix: () -> Unit) {
    FilterChip(
        selected = choisi,
        onClick = surChoix,
        label = { Text(libelle) },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag),
    )
}
