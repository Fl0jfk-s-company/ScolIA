package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AnomaliePaie
import fr.scolia.mobile.core.ArretPaie
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PeriodePaie
import fr.scolia.mobile.core.paieArreter
import fr.scolia.mobile.core.paieControles
import fr.scolia.mobile.core.paieMotiverAnomalie
import fr.scolia.mobile.core.paiePeriodes
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Arrêté de la paie » (une ligne dans [RegistreEcrans]). */
val ecranArretPaie = EcranDeclare(ArretPaie.MODULE) { m, _, _ -> EcranArretPaie(m) }

// « Arrêté de la paie » (socle 49, RH-M1) : les périodes, le résumé des anomalies du mois, le motif d'une anomalie et l'arrêt
// de la période. Le serveur décide de tout (droit `paie.arreter`, anomalie bloquante non motivée, refus de toucher à sa
// propre paie) ; la réouverture, le calcul, les bulletins et la DSN restent sur le web. Aucune rémunération affichée.

private fun <T> directArret(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

@Composable
fun EcranArretPaie(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    val fini: (String?) -> Unit = { message = it; version++ }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        Chargeur("arret-paie-$version", modele::sessionPerdue, { directArret(modele.client!!.paiePeriodes()) }) { l, _ ->
            if (l.isEmpty()) Text(ArretPaie.AUCUNE_PERIODE)
            ArretPaie.trier(l).take(4).forEach { p -> PeriodeVue(modele, p, fini) }
        }
    }
}

@Composable
private fun PeriodeVue(modele: AppModele, p: PeriodePaie, termine: (String?) -> Unit) {
    Titre("${ArretPaie.moisEnLettres(p.mois)} · ${ArretPaie.libelleEtat(p.etat)}")
    if (p.etat != "ouverte") return
    Chargeur("arret-paie-controles-${p.id}", modele::sessionPerdue, { directArret(modele.client!!.paieControles(p.id)) }) { anomalies, _ ->
        Text(ArretPaie.resume(anomalies), style = MaterialTheme.typography.bodyMedium)
        anomalies.forEach { a -> AnomalieVue(modele, p, a, termine) }
        BoutonArret(modele, p, ArretPaie.arretable(p, anomalies), termine)
    }
    HorizontalDivider()
}

@Composable
private fun AnomalieVue(modele: AppModele, p: PeriodePaie, a: AnomaliePaie, termine: (String?) -> Unit) {
    var saisie by remember(a.code, a.salarieId) { mutableStateOf(false) }
    var motif by remember(a.code, a.salarieId) { mutableStateOf("") }
    var envoi by remember(a.code, a.salarieId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Ligne(a.message, ArretPaie.libelleGravite(a.gravite), if (a.motivee) "Motivée" else "À motiver")
    if (a.gravite == "bloquante" && !a.motivee) {
        if (!saisie) {
            OutlinedButton(
                onClick = { saisie = true },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("arret-motiver-${a.code}"),
            ) { Text("Motiver cette anomalie") }
        } else {
            Text(ArretPaie.AIDE_MOTIF, style = MaterialTheme.typography.bodySmall)
            OutlinedTextField(motif, { motif = it.take(300) }, label = { Text("Motif") }, minLines = 2, modifier = Modifier.fillMaxWidth())
            OutlinedButton(
                enabled = ArretPaie.motifValide(motif) && !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                onClick = {
                    envoi = true
                    portee.launch {
                        var retour: String? = null
                        try {
                            modele.cles.executer(ArretPaie.intention("motif-${a.code}-${a.salarieId}", p.id)) { k -> modele.client!!.paieMotiverAnomalie(p.id, a, motif, k) }
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            retour = e.message ?: "Le motif n'a pas été enregistré."
                        }
                        envoi = false
                        saisie = false
                        termine(retour)
                    }
                },
            ) { Text("Enregistrer le motif") }
        }
    }
}

@Composable
private fun BoutonArret(modele: AppModele, p: PeriodePaie, possible: Boolean, termine: (String?) -> Unit) {
    var dialogue by remember(p.id) { mutableStateOf(false) }
    var envoi by remember(p.id) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    OutlinedButton(
        enabled = possible && !envoi,
        onClick = { dialogue = true },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("arret-paie-${p.id}"),
    ) { Text("Arrêter la période") }
    if (dialogue) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) dialogue = false },
            title = { Text("Arrêter ${ArretPaie.moisEnLettres(p.mois)} ?") },
            text = { Text(ArretPaie.AVERTISSEMENT_ARRET) },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    onClick = {
                        envoi = true
                        portee.launch {
                            var retour: String? = ArretPaie.ARRETEE
                            try {
                                modele.cles.executer(ArretPaie.intention("arret", p.id)) { k -> modele.client!!.paieArreter(p.id, k) }
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                retour = e.message ?: "La période n'a pas été arrêtée."
                            }
                            envoi = false
                            dialogue = false
                            termine(retour)
                        }
                    },
                ) { Text("Arrêter") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { dialogue = false }) { Text("Annuler") } },
        )
    }
}
