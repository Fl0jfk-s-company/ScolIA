package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Fin de séance du cahier de textes (socle 20, C11) : décodage du JSON serveur, règles de saisie, corps et clés. */
class FinSeanceTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val aujourdhui = LocalDate.of(2026, 12, 14)

    private val seances = """[
      {"seance_id":"s1","jour":"2026-12-14","heure_debut":"08:00:00","heure_fin":"08:55:00","classe_id":"c1","classe":"4e B","matiere_libelle":"Maths","statut":"prevue",
       "contenu":{"id":"k1","seance_id":"s1","auteur":"M. Durand","contenu":"Théorème de Thalès","ressources":"Manuel p. 120","version":2,"pieces":[],"updated_at":"2026-12-14T09:00:00Z"},"nb_travaux":1,"champ_futur":1},
      {"seance_id":"s2","jour":"2026-12-14","heure_debut":"09:00:00","heure_fin":"09:55:00","classe_id":"c2","classe":"3e A","matiere_libelle":"Maths","statut":"prevue","contenu":null,"nb_travaux":0},
      {"seance_id":"s3","jour":"2026-12-14","heure_debut":"07:00:00","heure_fin":"07:55:00","classe":"6e C","matiere_libelle":"Maths","statut":"annulee","contenu":null,"nb_travaux":0}]"""

    private fun liste() = Json { ignoreUnknownKeys = true }.decodeFromString(kotlinx.serialization.builtins.ListSerializer(SeanceCahier.serializer()), seances)

    @Test
    fun module_pour_le_professeur_qui_ecrit_au_cahier() {
        val droits = listOf(Droit("cahier.ecrire", "mes_classes"))
        assertTrue(Capacites.espacePour(me("prof"), droits).contient(Module.FIN_SEANCE))
        // Sans le droit d'écrire, ou sans cours à soi : pas d'écran.
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.lire", "mes_classes"))).contient(Module.FIN_SEANCE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "etablissement"))).contient(Module.FIN_SEANCE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Module.FIN_SEANCE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Module.FIN_SEANCE))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("prof"), droits).modules.last())
    }

    @Test
    fun decode_les_seances_et_ordonne() = runTest {
        val s = FauxServeur(mapOf("GET /cahier/seances?du=2026-12-14&au=2026-12-14" to ReponseHttp(200, seances)))
        val l = client(s).seancesCahier("2026-12-14")
        assertEquals(3, l.size)
        assertEquals("Théorème de Thalès", l[0].contenu?.contenu)
        assertEquals(listOf("s1", "s2", "s3"), FinSeance.ordonner(l.reversed()).map { it.seanceId }, "annulée en dernier, sinon par heure")
        assertEquals(1, FinSeance.aRenseigner(l), "la séance annulée n'attend rien")
    }

    @Test
    fun libelles() {
        val l = liste()
        assertEquals("08h00 – 08h55", FinSeance.creneau(l[0]))
        assertEquals("4e B · Maths", FinSeance.titreSeance(l[0]))
        assertEquals("Contenu renseigné · 1 travail donné", FinSeance.etat(l[0]))
        assertEquals("À renseigner", FinSeance.etat(l[1]))
        assertEquals("Séance annulée", FinSeance.etat(l[2]))
        assertFalse(FinSeance.saisissable(l[2]))
        assertEquals("14/12/2026", FinSeance.jourLisible("2026-12-14"))
        assertEquals("Contrôle annoncé", FinSeance.libelleType("controle"))
    }

    @Test
    fun contenu_controle_et_modification() {
        val s = liste()[0]
        assertEquals("Dites ce qui a été fait en classe.", FinSeance.erreurContenu("  \n ", ""))
        assertNull(FinSeance.erreurContenu("Thalès", ""))
        assertTrue(FinSeance.erreurContenu("x".repeat(FinSeance.MAX_CONTENU + 1), "")!!.contains("8000"))
        assertTrue(FinSeance.erreurContenu("x", "y".repeat(FinSeance.MAX_RESSOURCES + 1))!!.contains("4000"))
        assertFalse(FinSeance.modifie(s, " Théorème de Thalès \r\n", "Manuel p. 120"))
        assertTrue(FinSeance.modifie(s, "Théorème de Thalès", "Manuel p. 121"))
        assertTrue(FinSeance.modifie(liste()[1], "Cours", ""))
    }

    @Test
    fun travail_controle_avant_envoi() {
        val bon = SaisieTravail(FinSeance.A_FAIRE, "Exercices", "N° 3 à 6 p. 121", "16/12/2026", "20")
        assertNull(FinSeance.erreurTravail(bon, aujourdhui, "2026-12-14"))
        assertEquals("Donnez un titre au travail.", FinSeance.erreurTravail(bon.copy(titre = " "), aujourdhui, "2026-12-14"))
        assertEquals("Écrivez la consigne.", FinSeance.erreurTravail(bon.copy(consigne = ""), aujourdhui, "2026-12-14"))
        assertEquals("Choisissez le type de travail.", FinSeance.erreurTravail(bon.copy(type = "a_rendre"), aujourdhui, "2026-12-14"))
        assertTrue(FinSeance.erreurTravail(bon.copy(pourLe = "demain"), aujourdhui, "2026-12-14")!!.startsWith("Date attendue"))
        assertEquals("L'échéance ne peut pas être dans le passé.", FinSeance.erreurTravail(bon.copy(pourLe = "13/12/2026"), aujourdhui, "2026-12-14"))
        // Séance d'un jour passé rattrapée : l'échéance reste au moins la séance.
        assertEquals("L'échéance ne peut pas précéder la séance.", FinSeance.erreurTravail(bon.copy(pourLe = "14/12/2026"), aujourdhui, "2026-12-15"))
        assertTrue(FinSeance.erreurTravail(bon.copy(duree = "0"), aujourdhui, "2026-12-14")!!.contains("1 à 600"))
        assertTrue(FinSeance.erreurTravail(bon.copy(duree = "601"), aujourdhui, "2026-12-14")!!.contains("1 à 600"))
        assertTrue(FinSeance.erreurTravail(bon.copy(duree = "vingt"), aujourdhui, "2026-12-14")!!.contains("entier"))
        assertNull(FinSeance.erreurTravail(bon.copy(duree = ""), aujourdhui, "2026-12-14"))
    }

    @Test
    fun renseigner_envoie_un_put_avec_la_cle() = runTest {
        val s = FauxServeur(mapOf("PUT /cahier/seances/s2/contenu" to ReponseHttp(200, """{"id":"k2","seance_id":"s2","auteur":"M. Durand","contenu":"Cours","ressources":"","version":1,"pieces":[],"updated_at":"2026-12-14T10:00:00Z"}""")))
        val corps = FinSeance.corpsContenu("  Cours  ", "")
        val r = client(s).renseignerSeance("s2", corps, cle = "k1")
        assertEquals(1, r.version)
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        val j = Json.parseToJsonElement(req.corps!!).jsonObject
        assertEquals("Cours", j["contenu"]!!.jsonPrimitive.content)
        assertEquals(FinSeance.intentionContenu("s2", corps), FinSeance.intentionContenu("s2", FinSeance.corpsContenu("Cours", "")))
        assertTrue(FinSeance.intentionContenu("s2", corps) != FinSeance.intentionContenu("s3", corps))
    }

    @Test
    fun donner_un_travail_decode_la_charge() = runTest {
        val rep = """{"travail":{"id":"t1","seance_id":"s2","classe_id":"c2","groupe_id":null,"cible":"3e A","matiere_libelle":"Maths","auteur":"M. Durand","type_travail":"a_faire","titre":"Exercices","consigne":"N° 3","donne_le":"2026-12-14","pour_le":"2026-12-16","duree_estimee_min":20,"rendu_en_ligne":false,"date_limite":null,"acceptation_retard":true,"formats_acceptes":[],"version":1,"pieces":[]},
          "charge":{"jour":"2026-12-16","minutes":95,"nb_travaux":3,"nb_controles":1,"surcharge":true,"travaux":[]}}"""
        val s = FauxServeur(mapOf("POST /cahier/travaux" to ReponseHttp(201, rep)))
        val corps = FinSeance.corpsTravail("s2", SaisieTravail(FinSeance.A_FAIRE, " Exercices ", "N° 3", "16/12/2026", "20"))
        val r = client(s).donnerTravail(corps, cle = "k9")
        assertEquals("« Exercices » est ajouté au cahier de textes de 3e A.", FinSeance.libelleResultatTravail(r))
        assertTrue(FinSeance.libelleCharge(r.charge).startsWith("Le 16/12/2026 : 95 min de travail, 3 travaux, 1 contrôle."))
        assertTrue(FinSeance.libelleCharge(r.charge).contains("déplacer l'échéance"))
        assertFalse(FinSeance.libelleCharge(r.charge.copy(surcharge = false)).contains("déplacer"))
        val j = Json.parseToJsonElement(s.recues.single().corps!!).jsonObject
        assertEquals(setOf("seance_id", "type_travail", "titre", "consigne", "pour_le", "duree_estimee_min"), j.keys)
        assertEquals("2026-12-16", j["pour_le"]!!.jsonPrimitive.content)
        assertEquals("Exercices", j["titre"]!!.jsonPrimitive.content)
        assertEquals("k9", s.recues.single().entetes["Idempotency-Key"])
    }

    @Test
    fun la_duree_absente_n_est_pas_envoyee() {
        val c = FinSeance.corpsTravail("s2", SaisieTravail(FinSeance.CONTROLE, "DS", "Chapitre 4", "2026-12-18", ""))
        assertNull(c.dureeEstimeeMin)
        assertEquals("controle", c.typeTravail)
        val j = Json.parseToJsonElement(Json.encodeToString(NouveauTravailBody.serializer(), c)).jsonObject
        assertFalse("duree_estimee_min" in j.keys)
    }
}
