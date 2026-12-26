package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CampagnePrevention
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatSeancePreventionBody
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_MA_PREVENTION
import fr.scolia.mobile.core.MODULE_PASSATIONS_PREVENTION
import fr.scolia.mobile.core.Prevention
import fr.scolia.mobile.core.Recus
import fr.scolia.mobile.core.SeancePrevention
import fr.scolia.mobile.core.preventionCampagne
import fr.scolia.mobile.core.preventionCampagnes
import fr.scolia.mobile.core.preventionFamille
import fr.scolia.mobile.core.preventionNoterSeance
import fr.scolia.mobile.core.preventionOpposer
import kotlinx.coroutines.launch

val ecranMaPrevention = EcranDeclare(MODULE_MA_PREVENTION) { m, _, _ -> EcranMaPrevention(m) }
val ecranPassationsPrevention = EcranDeclare(MODULE_PASSATIONS_PREVENTION) { m, _, _ -> EcranPassationsPrevention(m) }

/** Exécute une écriture et rend le message d'erreur à afficher (`null` : réussi). */
private suspend fun ecrire(modele: AppModele, geste: suspend () -> Unit): String? = try {
    geste()
    null
} catch (e: ErreurApi.NonAuthentifie) {
    modele.sessionPerdue()
    null
} catch (e: ErreurApi.AppliTropAncienne) {
    MiseAJour.exiger(e.message)
    null
} catch (e: kotlinx.coroutines.CancellationException) {
    throw e
} catch (e: ErreurApi.HorsLigne) {
    "La connexion a échoué : rouvrez l'écran pour vérifier avant de recommencer."
} catch (e: Exception) {
    e.message
}

/** Famille : ce qui est prévu pour chaque enfant et l'opposition. Aucun cache hors ligne. */
@Composable
fun EcranMaPrevention(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Prévention")
        MessageErreur(erreur)
        Chargeur(version, modele::sessionPerdue, {
            Lecture(client.preventionFamille(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun questionnaire n'est annoncé pour vos enfants.", Modifier.testTag("prevention-vide"))
            liste.forEach { c ->
                Card(Modifier.fillMaxWidth().testTag("prevention-${c.campagneId}-${c.eleveId}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("${c.prenom} : ${Prevention.libelleNature(c.nature)}", style = MaterialTheme.typography.titleMedium)
                        Text(Prevention.periode(c.debut, c.fin))
                        Text(c.texte)
                        if (c.opposee) Text("Une opposition à la participation est enregistrée.", color = MaterialTheme.colorScheme.error)
                        if (c.peutEcrire) {
                            OutlinedButton(
                                enabled = !envoi,
                                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                                onClick = {
                                    envoi = true
                                    portee.launch {
                                        erreur = ecrire(modele) {
                                            modele.cles.executer("prevention:${c.campagneId}:${c.eleveId}:${!c.opposee}") { k ->
                                                client.preventionOpposer(c.campagneId, c.eleveId, !c.opposee, k)
                                            }
                                        }
                                        envoi = false
                                        version++
                                    }
                                },
                            ) { Text(if (c.opposee) "Retirer mon opposition" else "M'opposer à la participation de mon enfant") }
                        }
                    }
                }
            }
        }
    }
}

/** Personne désignée : ses séances, les élèves à ne pas solliciter, les nombres de copies. */
@Composable
fun EcranPassationsPrevention(modele: AppModele) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf<CampagnePrevention?>(null) }
    var version by remember { mutableIntStateOf(0) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val c = ouverte
        if (c == null) {
            Titre("Passations de prévention")
            Chargeur(version, modele::sessionPerdue, {
                Lecture(client.preventionCampagnes(), false, System.currentTimeMillis())
            }) { liste, _ ->
                if (liste.isEmpty()) Text("Aucune campagne ne vous concerne.", Modifier.testTag("passations-vide"))
                liste.forEach { campagne ->
                    Card(onClick = { ouverte = campagne }, modifier = Modifier.fillMaxWidth().testTag("campagne-${campagne.id}")) {
                        Column(Modifier.padding(16.dp)) {
                            Text(Prevention.libelleNature(campagne.nature), style = MaterialTheme.typography.titleMedium)
                            Text(Prevention.periode(campagne.debut, campagne.fin))
                        }
                    }
                }
            }
        } else {
            OutlinedButton(onClick = { ouverte = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Campagnes") }
            Titre(Prevention.libelleNature(c.nature))
            Chargeur(version, modele::sessionPerdue, {
                Lecture(client.preventionCampagne(c.id), false, System.currentTimeMillis())
            }) { detail, _ ->
                if (detail.seances.isEmpty()) Text("Aucune séance n'est prévue.")
                detail.seances.forEach { s -> CarteSeance(modele, detail.campagne, s) { version++ } }
            }
        }
    }
}

@Composable
private fun CarteSeance(modele: AppModele, c: CampagnePrevention, s: SeancePrevention, apres: () -> Unit) {
    val client = modele.client!!
    var recueillis by remember { mutableStateOf("") }
    var nominatifs by remember { mutableStateOf("") }
    var preoccupants by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun noter(corps: EtatSeancePreventionBody) {
        envoi = true
        portee.launch {
            erreur = ecrire(modele) {
                modele.cles.executer("prevention-seance:${s.id}:$corps") { k -> client.preventionNoterSeance(s.id, corps, k) }
            }
            envoi = false
            if (erreur == null) apres()
        }
    }

    Card(Modifier.fillMaxWidth().testTag("seance-${s.id}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("${s.classe} · ${Recus.date(s.prevueLe)} · ${Prevention.libelleEtat(s.etat)}", style = MaterialTheme.typography.titleMedium)
            if (s.opposes.isNotEmpty()) {
                Text("Ne pas proposer le questionnaire à : ${s.opposes.joinToString()}", color = MaterialTheme.colorScheme.error)
            }
            Prevention.comptes(s)?.let { Text(it) }
            if (Prevention.aNoter(c, s)) {
                OutlinedTextField(recueillis, { recueillis = it }, label = { Text("Réponses recueillies") }, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(nominatifs, { nominatifs = it }, label = { Text("Dont nominatives") }, modifier = Modifier.fillMaxWidth())
                OutlinedTextField(preoccupants, { preoccupants = it }, label = { Text("Dont préoccupantes") }, modifier = Modifier.fillMaxWidth())
                MessageErreur(erreur)
                val corps = Prevention.faite(recueillis, nominatifs, preoccupants)
                Button(
                    onClick = { corps?.let(::noter) },
                    enabled = !envoi && corps != null,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) { Text("Séance faite") }
                OutlinedButton(
                    onClick = { noter(EtatSeancePreventionBody("reportee")) },
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) { Text("Séance reportée") }
            }
        }
    }
}
