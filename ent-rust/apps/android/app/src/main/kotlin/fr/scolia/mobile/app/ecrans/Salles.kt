package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ContexteSalles
import fr.scolia.mobile.core.DemandeSalle
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ReservationSalle
import fr.scolia.mobile.core.Salle
import fr.scolia.mobile.core.Salles
import fr.scolia.mobile.core.annulerReservation
import fr.scolia.mobile.core.contexteSalles
import fr.scolia.mobile.core.deplacerReservation
import fr.scolia.mobile.core.mesReservations
import fr.scolia.mobile.core.planningSalle
import fr.scolia.mobile.core.reserverSalle
import fr.scolia.mobile.core.salles
import kotlinx.coroutines.launch
import java.time.LocalDate

private fun <T> frais(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Choix dans une liste (salle, collègue, répétition). */
@Composable
private fun Choix(libelle: String, valeur: String, options: List<Pair<String?, String>>, tag: String, surChoix: (String?) -> Unit) {
    var ouvert by remember { mutableStateOf(false) }
    Column {
        OutlinedButton(onClick = { ouvert = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag)) {
            Text("$libelle : $valeur")
        }
        DropdownMenu(expanded = ouvert, onDismissRequest = { ouvert = false }) {
            options.forEach { (id, nom) ->
                DropdownMenuItem(text = { Text(nom) }, onClick = { ouvert = false; surChoix(id) })
            }
        }
    }
}

/**
 * Salles (personnel) : planning du jour d'une salle, réservation (une date ou chaque semaine, pour soi ou un collègue),
 * mes réservations à déplacer ou annuler. La grille de la semaine, les règles et la validation sont sur le web.
 */
@Composable
fun EcranSalles(modele: AppModele, retour: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var salle by remember { mutableStateOf<String?>(null) }
    var jour by remember { mutableStateOf(LocalDate.now().toString()) }
    var debut by remember { mutableStateOf("14:00") }
    var fin by remember { mutableStateOf("15:00") }
    var intitule by remember { mutableStateOf("") }
    var classe by remember { mutableStateOf("") }
    var pour by remember { mutableStateOf<String?>(null) }
    var semaines by remember { mutableIntStateOf(0) }
    var jusquau by remember { mutableStateOf("") }
    var deplacee by remember { mutableStateOf<ReservationSalle?>(null) }
    var serie by remember { mutableStateOf(false) }
    var partielle by remember { mutableStateOf<DemandeSalle?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun lancer(appel: suspend () -> String) = portee.launch {
        erreur = null
        message = null
        envoi = true
        try {
            message = appel()
            version++
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message
        } finally {
            envoi = false
        }
    }

    fun reserver(d: DemandeSalle) = lancer {
        val r = modele.cles.executer("salle:$d", famille = "salle:") { k -> client.reserverSalle(d, k) }
        partielle = d.copy(confirmerPartiel = true).takeIf { Salles.datesLibres(r) > 0 }
        Salles.resume(r)
    }

    fun valider() {
        val s = Salles.Saisie(salle, jour, debut, fin, intitule, classe = classe, pourUserId = pour, semaines = semaines, jusquau = jusquau)
        val controle = Salles.erreur(if (deplacee != null) s.copy(semaines = 0) else s)
        if (controle != null) {
            erreur = controle
            return
        }
        partielle = null
        val ancienne = deplacee
        if (ancienne == null) {
            reserver(Salles.demande(s))
        } else {
            val d = Salles.deplacement(s, serie)
            lancer {
                val r = modele.cles.executer("salle-deplacer:${ancienne.id}:$d", famille = "salle-deplacer:${ancienne.id}:") { k ->
                    client.deplacerReservation(ancienne.id, d, k)
                }
                if (r.ecrit) deplacee = null
                Salles.resume(r, deplacement = true)
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Agenda") }
        Titre("Salles")
        Chargeur("salles-base", modele::sessionPerdue, { frais(client.salles() to client.contexteSalles()) }) { base, _ ->
            val (liste, contexte) = base
            Formulaire(
                liste, contexte, salle, { salle = it }, pour, { pour = it }, semaines, { semaines = it },
                deplacee != null,
            )
        }
        OutlinedTextField(jour, { jour = it }, label = { Text("Jour (AAAA-MM-JJ)") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("salle-jour"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(debut, { debut = it }, label = { Text("De") }, singleLine = true, modifier = Modifier.weight(1f).testTag("salle-debut"))
            OutlinedTextField(fin, { fin = it }, label = { Text("À") }, singleLine = true, modifier = Modifier.weight(1f).testTag("salle-fin"))
        }
        OutlinedTextField(intitule, { intitule = it }, label = { Text("Objet") }, modifier = Modifier.fillMaxWidth().testTag("salle-objet"))
        if (deplacee == null) {
            OutlinedTextField(classe, { classe = it }, label = { Text("Classe (facultatif)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            if (semaines > 0) {
                OutlinedTextField(jusquau, { jusquau = it }, label = { Text("Jusqu'au (AAAA-MM-JJ)") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("salle-jusquau"))
            }
        }
        MessageErreur(erreur)
        message?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("salle-message")) }
        Button(onClick = { valider() }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("salle-reserver")) {
            Text(if (deplacee == null) "Réserver" else "Enregistrer le déplacement")
        }
        partielle?.let { d ->
            OutlinedButton(onClick = { partielle = null; reserver(d) }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Text("Réserver les dates libres")
            }
        }
        if (deplacee != null) {
            TextButton(onClick = { deplacee = null }) { Text("Abandonner le déplacement") }
        }

        salle?.let { id ->
            Text("Planning du jour", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
            Chargeur(listOf(id, jour, version), modele::sessionPerdue, {
                val j = runCatching { LocalDate.parse(jour.trim()) }.getOrDefault(LocalDate.now())
                frais(client.planningSalle(id, j.toString()))
            }) { p, _ ->
                val lignes = Salles.lignes(p)
                if (lignes.isEmpty()) Text("Salle libre toute la journée.")
                lignes.forEach { (heures, titre) -> Ligne(titre, heures, null, Modifier) }
            }
        }

        Text("Mes réservations", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        Chargeur(version, modele::sessionPerdue, {
            frais(client.mesReservations(LocalDate.now().toString(), LocalDate.now().plusDays(90).toString()))
        }) { miennes, _ ->
            if (miennes.isEmpty()) Text("Aucune réservation à venir.")
            miennes.forEach { r ->
                Ligne("${r.salleLibelle} · ${r.intitule}", Salles.quand(r), Salles.libelleStatut(r.statut), Modifier)
                if (r.modifiable) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        fun reprendre(toute: Boolean) {
                            deplacee = r
                            serie = toute
                            salle = r.salleId
                            jour = r.jour
                            debut = r.heureDebut.take(5)
                            fin = r.heureFin.take(5)
                            intitule = r.intitule
                            message = if (toute) "Déplacement de toute la série à venir." else null
                        }
                        TextButton(onClick = { reprendre(false) }) { Text("Déplacer") }
                        TextButton(onClick = { lancer { client.annulerReservation(r.id); "Réservation annulée." } }, enabled = !envoi) { Text("Annuler") }
                        if (r.serieId != null) {
                            TextButton(onClick = { reprendre(true) }) { Text("Série") }
                            TextButton(onClick = { lancer { client.annulerReservation(r.id, serie = true); "Série annulée." } }, enabled = !envoi) { Text("Annuler la série") }
                        }
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun Formulaire(
    salles: List<Salle>,
    contexte: ContexteSalles,
    salle: String?,
    surSalle: (String?) -> Unit,
    pour: String?,
    surPour: (String?) -> Unit,
    semaines: Int,
    surSemaines: (Int) -> Unit,
    deplacement: Boolean,
) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        val reservables = salles.filter { it.mode != "jamais" }
        Choix(
            "Salle",
            salles.firstOrNull { it.id == salle }?.libelle ?: "à choisir",
            reservables.map { it.id to (it.libelle + if (it.mode == "sur_validation") " (sur validation)" else "") },
            "salle-choix",
            surSalle,
        )
        if (!deplacement) {
            if (contexte.peutReserverPourCollegue) {
                Choix(
                    "Pour",
                    contexte.collegues.firstOrNull { it.id == pour }?.nom ?: "moi",
                    listOf<Pair<String?, String>>(null to "Moi") + contexte.collegues.map { it.id to it.nom },
                    "salle-pour",
                    surPour,
                )
            }
            val libelles = listOf("une seule fois", "chaque semaine", "toutes les deux semaines")
            Choix("Répéter", libelles[semaines], libelles.mapIndexed { i, l -> i.toString() to l }, "salle-repetition") {
                surSemaines(it?.toIntOrNull() ?: 0)
            }
        }
    }
}
