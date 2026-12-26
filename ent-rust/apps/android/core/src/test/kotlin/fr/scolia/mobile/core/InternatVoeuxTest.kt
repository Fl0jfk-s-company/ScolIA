package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Internat : vœux de cohabitation » (socle 41, famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class InternatVoeuxTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val camarades = """[{"eleve_id":"c1","prenom":"Camille","nom":"Durand"},{"eleve_id":"c2","prenom":"Inès","nom":"Martin"},{"eleve_id":"c3","prenom":"Noé","nom":"Petit"},{"eleve_id":"c4","prenom":"Zoé","nom":"Roux"}]"""

    @Test
    fun annees_vue_et_saisie() = runTest {
        val s = FauxServeur(mapOf(
            "GET /internat/rentree/voeux/famille/annees" to ReponseHttp(200, """[
              {"annee_id":"a2","libelle":"2027-2028","rentree":"2027-09-01","eleve_id":"e1","prenom":"Léa"},
              {"annee_id":"a1","libelle":"2026-2027","rentree":"2026-09-01","eleve_id":"e2","prenom":"Adam"},
              {"annee_id":"a1","libelle":"2026-2027","rentree":"2026-09-01","eleve_id":"e1","prenom":"Léa"}]"""),
            "GET /internat/rentree/voeux/famille?annee_id=a1&eleve_id=e%201" to ReponseHttp(200, """{"camarades":$camarades,"choisis":["c2","zz"]}"""),
            "PUT /internat/rentree/voeux/famille" to ReponseHttp(200, """{"camarades":$camarades,"choisis":["c2","c1"]}"""),
        ))
        val c = client(s)
        val annees = InternatVoeux.ordonner(c.anneesVoeuxFamille())
        assertEquals(listOf("e2" to "a1", "e1" to "a1", "e1" to "a2"), annees.map { it.eleveId to it.anneeId })  // rentrée, puis prénom
        assertEquals("2026-2027 · rentrée le 01/09/2026", InternatVoeux.libelleAnnee(annees[0]))
        val v = c.voeuxFamille("a1", "e 1")
        assertEquals(4, v.camarades.size)
        // Un identifiant que le serveur ne propose pas n'est jamais repris dans le brouillon.
        assertEquals(listOf("c2"), InternatVoeux.choixInitiaux(v))
        val a = VoeuxAnneeFamille("a1", "2026-2027", "2026-09-01", "e1", "Léa")
        val saisie = InternatVoeux.corps(a, listOf("c2", "c1"))
        assertEquals(listOf("c2", "c1"), c.saisirVoeuxFamille(saisie, "k1").choisis)
        assertEquals("""{"annee_id":"a1","eleve_id":"e1","avec":["c2","c1"]}""", s.recues.last().corps)
        assertEquals("internat-voeux:e1:a1:c2,c1", InternatVoeux.intention(a, listOf("c2", "c1")))
        assertEquals("internat-voeux:e1:a1:", InternatVoeux.famille(a))
    }

    @Test
    fun brouillon_ajouter_retirer_monter_et_maximum() {
        val v = VoeuxFamille(
            listOf(CamaradeVoeu("c1", "Camille", "Durand"), CamaradeVoeu("c2", "Inès", "Martin"), CamaradeVoeu("c3", "Noé", "Petit"), CamaradeVoeu("c4", "Zoé", "Roux")),
            listOf("c1"),
        )
        var choix = InternatVoeux.choixInitiaux(v)
        assertFalse(InternatVoeux.modifie(v, choix))
        choix = InternatVoeux.ajouter(choix, "c2")
        choix = InternatVoeux.ajouter(choix, "c2")  // pas de doublon
        choix = InternatVoeux.ajouter(choix, "c3")
        assertEquals(listOf("c1", "c2", "c3"), choix)
        assertEquals(listOf("c1", "c2", "c3"), InternatVoeux.ajouter(choix, "c4"))  // trois au plus
        assertTrue(InternatVoeux.proposables(v, choix).isEmpty())
        assertTrue(InternatVoeux.modifie(v, choix))
        choix = InternatVoeux.monter(choix, "c3")
        assertEquals(listOf("c1", "c3", "c2"), choix)
        assertEquals(choix, InternatVoeux.monter(choix, "c1"))  // le premier ne monte pas
        assertEquals(choix, InternatVoeux.monter(choix, "inconnu"))
        choix = InternatVoeux.retirer(choix, "c1")
        assertEquals(listOf("c3", "c2"), choix)
        assertEquals(listOf("c1", "c4"), InternatVoeux.proposables(v, choix).map { it.eleveId })
        assertEquals("1. Noé Petit", InternatVoeux.ligneChoix(v, "c3", 1))
        assertEquals("Vœux : 1. Noé Petit ; 2. Inès Martin", InternatVoeux.resume(v, choix))
        assertEquals("Aucun vœu pour le moment.", InternatVoeux.resume(v, emptyList()))
        // Retirer tout est un enregistrement possible (le serveur remplace les vœux actifs).
        assertTrue(InternatVoeux.modifie(v, emptyList()))
    }

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(InternatVoeux.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(InternatVoeux.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("internat.lire", "etablissement"))).contient(InternatVoeux.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(InternatVoeux.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "internat_voeux",
            mapOf(
                "annees" to { c -> c.anneesVoeuxFamille() },
                "voeux" to { c -> c.voeuxFamille("a1", "e1") },
                "saisir" to { c -> c.saisirVoeuxFamille(VoeuxFamilleSaisie("a1", "e1", listOf("c2", "c1"))) },
            ),
        )
    }
}
